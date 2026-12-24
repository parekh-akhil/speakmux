//! A local WebSocket server that plays the provider's side of a live session
//! and remembers what the adapter sent.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::{WebSocketStream, accept_hdr_async};
use url::Url;

use super::harness::test_context;
use crate::speech::ProviderContext;

/// One thing a [`SocketServer`] does during a session, once the one before
/// it is done.
#[derive(Debug, Clone)]
pub enum Act {
    /// It sends this text.
    Say(String),
    /// It sends this text as a binary message.
    SayBinary(String),
    /// It waits until it has this many bytes of audio in all.
    Heard(usize),
    /// It waits for a text message that holds this.
    Told(&'static str),
    /// It waits until it has this many text messages in all.
    Texts(usize),
    /// It sends nothing for this long.
    Wait(Duration),
    /// It closes the session with this code.
    Close(u16),
    /// It closes the session with this code and reason.
    CloseFor(u16, &'static str),
    /// It drops the connection.
    Drop,
}

/// What a session of a [`SocketServer`] was sent.
#[derive(Debug, Clone, Default)]
pub struct SocketSeen {
    /// The path and the query of the request.
    pub target: String,
    /// The headers of the request, their names in lower case.
    pub headers: Vec<(String, String)>,
    /// The audio, in one piece.
    pub audio: Vec<u8>,
    /// The length of each message of it.
    pub pieces: Vec<usize>,
    /// The text messages, in order.
    pub texts: Vec<String>,
}

impl SocketSeen {
    /// The value of the header `name`, in lower case.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        let found = self.headers.iter().find(|(header, _)| header == name);
        found.map(|(_, value)| value.as_str())
    }
}

/// A server that plays the same acts to every client. After the last act it
/// reads on until the client leaves. It stops when dropped.
#[derive(Debug)]
pub struct SocketServer {
    url: Url,
    seen: Arc<Mutex<SocketSeen>>,
    task: JoinHandle<()>,
}

impl SocketServer {
    /// Starts a server that answers the request for a WebSocket with
    /// `headers` and then plays `acts`, on a port the system chooses.
    ///
    /// # Panics
    ///
    /// Panics when the server cannot start.
    pub async fn play(headers: &[(&'static str, &'static str)], acts: Vec<Act>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a local port can be bound");
        let addr = listener.local_addr().expect("a bound port has an address");
        let seen = Arc::new(Mutex::new(SocketSeen::default()));
        let headers = headers.to_vec();
        let task = {
            let seen = Arc::clone(&seen);
            tokio::spawn(async move {
                while let Ok((stream, _)) = listener.accept().await {
                    let session = Session {
                        seen: Arc::clone(&seen),
                    };
                    tokio::spawn(session.run(stream, headers.clone(), acts.clone()));
                }
            })
        };
        Self {
            url: Url::parse(&format!("http://{addr}/v1/")).expect("the address is a URL"),
            seen,
            task,
        }
    }

    /// The base URL of the server, with the path `/v1/`.
    #[must_use]
    pub fn url(&self) -> Url {
        self.url.clone()
    }

    /// Builds a provider that talks to this server: `build` is given the
    /// server's base URL and the [`test_context`].
    pub fn provider<P>(&self, build: impl FnOnce(Url, ProviderContext) -> P) -> P {
        build(self.url(), test_context())
    }

    /// What was sent so far.
    #[must_use]
    pub fn seen(&self) -> SocketSeen {
        locked(&self.seen).clone()
    }
}

impl Drop for SocketServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn locked(seen: &Mutex<SocketSeen>) -> std::sync::MutexGuard<'_, SocketSeen> {
    seen.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Session {
    seen: Arc<Mutex<SocketSeen>>,
}

impl Session {
    async fn run(
        self,
        stream: TcpStream,
        headers: Vec<(&'static str, &'static str)>,
        acts: Vec<Act>,
    ) {
        let seen = Arc::clone(&self.seen);
        // The error type is tungstenite's.
        #[allow(clippy::result_large_err)]
        let accept = move |request: &Request, mut answer: Response| {
            let mut seen = locked(&seen);
            seen.target = request.uri().to_string();
            seen.headers = request
                .headers()
                .iter()
                .map(|(name, value)| {
                    let value = String::from_utf8_lossy(value.as_bytes());
                    (name.as_str().to_owned(), value.into_owned())
                })
                .collect();
            for (name, value) in headers {
                let value = value.parse().expect("the header of the script is valid");
                answer.headers_mut().insert(name, value);
            }
            Ok::<Response, ErrorResponse>(answer)
        };
        let Ok(mut socket) = accept_hdr_async(stream, accept).await else {
            return;
        };
        for act in acts {
            let going = match act {
                Act::Say(text) => socket.send(Message::text(text)).await.is_ok(),
                Act::SayBinary(text) => socket
                    .send(Message::binary(text.into_bytes()))
                    .await
                    .is_ok(),
                Act::Heard(bytes) => {
                    self.read_until(&mut socket, |seen| seen.audio.len() >= bytes)
                        .await
                }
                Act::Told(part) => {
                    self.read_until(&mut socket, |seen| {
                        seen.texts.iter().any(|text| text.contains(part))
                    })
                    .await
                }
                Act::Texts(count) => {
                    self.read_until(&mut socket, |seen| seen.texts.len() >= count)
                        .await
                }
                Act::Wait(time) => {
                    tokio::time::sleep(time).await;
                    true
                }
                Act::Close(code) => close(&mut socket, code, "").await,
                Act::CloseFor(code, reason) => close(&mut socket, code, reason).await,
                Act::Drop => false,
            };
            if !going {
                return;
            }
        }
        self.read_until(&mut socket, |_| false).await;
    }

    /// Reads until `enough` says so; `false` when the client left first.
    async fn read_until(
        &self,
        socket: &mut WebSocketStream<TcpStream>,
        enough: impl Fn(&SocketSeen) -> bool,
    ) -> bool {
        loop {
            if enough(&locked(&self.seen)) {
                return true;
            }
            match socket.next().await {
                Some(Ok(Message::Binary(audio))) => {
                    let mut seen = locked(&self.seen);
                    seen.pieces.push(audio.len());
                    seen.audio.extend_from_slice(&audio);
                }
                Some(Ok(Message::Text(text))) => {
                    locked(&self.seen).texts.push(text.as_str().to_owned());
                }
                Some(Ok(_)) => {}
                None | Some(Err(_)) => return false,
            }
        }
    }
}

/// Closes `socket`; whether the server goes on, which it does to read the
/// answer.
async fn close(socket: &mut WebSocketStream<TcpStream>, code: u16, reason: &'static str) -> bool {
    let frame = CloseFrame {
        code: code.into(),
        reason: reason.into(),
    };
    let _ = socket.close(Some(frame)).await;
    true
}
