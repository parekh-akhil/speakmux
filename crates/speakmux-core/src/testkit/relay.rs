//! The relay: a local WebSocket server a live test puts between a provider
//! and the real vendor, so that what the vendor says can be kept.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use reqwest::StatusCode;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio::time::Instant;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::Role;
use url::Url;

use super::frames::Frame;
use crate::speech::{ProviderContext, http_client};

/// What was said, and when.
type Kept = Arc<Mutex<Vec<(Instant, Frame)>>>;

/// The longest head of a request that is read.
const MOST_HEAD: usize = 64 * 1_024;

/// A local WebSocket server that passes a session on to a real provider in
/// both directions, message by message, and keeps what was said as
/// [`Frame`]s. It stops when dropped.
///
/// Of a request nothing is kept: not its address and not its headers, so not
/// the credential.
pub struct Relay {
    url: Url,
    frames: Kept,
    task: JoinHandle<()>,
}

impl Relay {
    /// Starts a relay to `upstream`, a provider's base URL such as
    /// `https://api.example.com/v1`. A request to any path goes to that path
    /// of the same host.
    ///
    /// # Panics
    ///
    /// Panics when the relay cannot start.
    pub async fn to(upstream: Url) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a local port can be bound");
        let addr = listener.local_addr().expect("a bound port has an address");
        let frames = Kept::default();
        let url =
            Url::parse(&format!("http://{addr}{}", upstream.path())).expect("the address is a URL");
        let task = {
            let frames = Arc::clone(&frames);
            tokio::spawn(async move {
                while let Ok((stream, _)) = listener.accept().await {
                    tokio::spawn(pass_on(stream, upstream.clone(), Arc::clone(&frames)));
                }
            })
        };
        Self { url, frames, task }
    }

    /// Builds a provider that reaches its vendor through the relay.
    pub fn provider<P>(
        &self,
        build: impl FnOnce(Url, ProviderContext) -> P,
        context: ProviderContext,
    ) -> P {
        build(self.url.clone(), context)
    }

    /// What was said so far, in the order the relay saw it.
    #[must_use]
    pub fn frames(&self) -> Vec<Frame> {
        let frames = locked(&self.frames);
        frames.iter().map(|(_, frame)| frame.clone()).collect()
    }

    /// The same, each with the time since the first.
    #[must_use]
    pub fn timeline(&self) -> Vec<(Duration, Frame)> {
        let frames = locked(&self.frames);
        let Some(&(began, _)) = frames.first() else {
            return Vec::new();
        };
        let since = |(at, frame): &(Instant, Frame)| (*at - began, frame.clone());
        frames.iter().map(since).collect()
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn locked(
    frames: &Mutex<Vec<(Instant, Frame)>>,
) -> std::sync::MutexGuard<'_, Vec<(Instant, Frame)>> {
    frames.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Passes the session that `stream` asks for on to `upstream`; `None` when
/// either side cannot be read.
async fn pass_on(mut stream: TcpStream, upstream: Url, frames: Kept) -> Option<()> {
    let (target, headers) = head(&mut stream).await?;
    let url = upstream.join(&target).ok()?;
    let request = http_client().ok()?.get(url).headers(headers);
    let answer = request.send().await.ok()?;
    let status = answer.status();
    let mut reply = format!("HTTP/1.1 {status}\r\n").into_bytes();
    for (name, value) in answer.headers() {
        if name != "transfer-encoding" && name != "content-length" {
            reply.extend_from_slice(name.as_str().as_bytes());
            reply.extend_from_slice(b": ");
            reply.extend_from_slice(value.as_bytes());
            reply.extend_from_slice(b"\r\n");
        }
    }
    if status != StatusCode::SWITCHING_PROTOCOLS {
        let body = answer.bytes().await.ok()?;
        reply.extend_from_slice(format!("content-length: {}\r\n\r\n", body.len()).as_bytes());
        reply.extend_from_slice(&body);
        return stream.write_all(&reply).await.ok();
    }
    reply.extend_from_slice(b"\r\n");
    stream.write_all(&reply).await.ok()?;
    let provider = answer.upgrade().await.ok()?;
    let mut provider = WebSocketStream::from_raw_socket(provider, Role::Client, None).await;
    let mut client = WebSocketStream::from_raw_socket(stream, Role::Server, None).await;
    let keep = |frame| locked(&frames).push((Instant::now(), frame));
    loop {
        tokio::select! {
            said = provider.next() => {
                let said = said?.ok()?;
                match &said {
                    Message::Text(text) => keep(Frame::Said(text.as_str().to_owned())),
                    Message::Binary(bytes) => {
                        keep(Frame::SaidBinary(String::from_utf8(bytes.to_vec()).ok()?));
                    }
                    Message::Close(frame) => {
                        let code = frame.as_ref().map_or(1_005, |frame| u16::from(frame.code));
                        keep(Frame::Closed(code));
                    }
                    _ => {}
                }
                client.send(said).await.ok()?;
            }
            heard = client.next() => {
                let heard = heard?.ok()?;
                match &heard {
                    Message::Text(text) => keep(Frame::HeardText(text.len())),
                    Message::Binary(bytes) => keep(Frame::HeardAudio(bytes.len())),
                    _ => {}
                }
                provider.send(heard).await.ok()?;
            }
        }
    }
}

/// The path with the query of the request `stream` begins with, and its
/// headers but for the host.
async fn head(stream: &mut TcpStream) -> Option<(String, HeaderMap)> {
    let mut read = Vec::new();
    // A client of a WebSocket sends nothing after the head until it is
    // answered.
    while !read.ends_with(b"\r\n\r\n") {
        if read.len() > MOST_HEAD || stream.read_buf(&mut read).await.ok()? == 0 {
            return None;
        }
    }
    let text = String::from_utf8(read).ok()?;
    let mut lines = text.split("\r\n");
    let target = lines.next()?.split(' ').nth(1)?.to_owned();
    let mut headers = HeaderMap::new();
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = HeaderName::from_bytes(name.as_bytes()).ok()?;
        if name != "host" {
            headers.append(name, HeaderValue::from_str(value.trim()).ok()?);
        }
    }
    Some((target, headers))
}
