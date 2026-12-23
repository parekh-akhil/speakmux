//! A local server that sends an answer in timed pieces and can break off:
//! what the replay server, which answers at once and whole, cannot show.

use std::fmt::Write as _;
use std::time::Duration;

use bytes::Bytes;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use url::Url;

/// One step of the body of a [`ChunkServer`]'s answer.
#[derive(Debug, Clone)]
pub enum Chunk {
    /// These bytes, sent at once as one chunk.
    Send(Bytes),
    /// Nothing for this long.
    Wait(Duration),
    /// The connection is closed without the end of the body.
    Break,
}

/// A server that answers every request with one answer, sent in pieces. It
/// stops when dropped.
#[derive(Debug)]
pub struct ChunkServer {
    url: Url,
    task: JoinHandle<()>,
}

impl ChunkServer {
    /// Starts a server that answers with `status`, `content_type` and the
    /// `body`, on a port the system chooses.
    ///
    /// # Panics
    ///
    /// Panics when the server cannot start.
    pub async fn start(status: u16, content_type: &str, body: Vec<Chunk>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a local port can be bound");
        let addr = listener.local_addr().expect("a bound port has an address");
        let mut head = String::new();
        // Writing to a string cannot fail.
        let _ = write!(
            head,
            "HTTP/1.1 {status} Scripted\r\ncontent-type: {content_type}\r\n\
             transfer-encoding: chunked\r\nconnection: close\r\n\r\n"
        );
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(answer(stream, head.clone(), body.clone()));
            }
        });
        Self {
            url: Url::parse(&format!("http://{addr}/v1/")).expect("the address is a URL"),
            task,
        }
    }

    /// The base URL of the server, with the path `/v1/`.
    #[must_use]
    pub fn url(&self) -> Url {
        self.url.clone()
    }
}

impl Drop for ChunkServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Reads one request and answers it. A client that leaves ends it.
async fn answer(mut stream: TcpStream, head: String, body: Vec<Chunk>) {
    if read_request(&mut stream).await.is_none() || stream.write_all(head.as_bytes()).await.is_err()
    {
        return;
    }
    for chunk in body {
        let written = match chunk {
            Chunk::Send(bytes) => {
                let mut framed = format!("{:x}\r\n", bytes.len()).into_bytes();
                framed.extend_from_slice(&bytes);
                framed.extend_from_slice(b"\r\n");
                stream.write_all(&framed).await
            }
            Chunk::Wait(time) => {
                tokio::time::sleep(time).await;
                Ok(())
            }
            Chunk::Break => return,
        };
        if written.is_err() {
            return;
        }
    }
    let _ = stream.write_all(b"0\r\n\r\n").await;
}

/// Reads a request with its body, so that closing the connection later does
/// not throw the answer away. `None` when the client leaves first.
async fn read_request(stream: &mut TcpStream) -> Option<()> {
    let mut read = Vec::new();
    loop {
        let mut buffer = [0_u8; 4_096];
        let count = stream.read(&mut buffer).await.ok().filter(|&n| n > 0)?;
        read.extend_from_slice(&buffer[..count]);
        let Some(end) = read.windows(4).position(|four| four == b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&read[..end]).to_ascii_lowercase();
        let length: usize = head
            .lines()
            .find_map(|line| line.strip_prefix("content-length:"))
            .and_then(|length| length.trim().parse().ok())
            .unwrap_or(0);
        if read.len() >= end + 4 + length {
            return Some(());
        }
    }
}
