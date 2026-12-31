//! Fetching a file: over the network, going on where an earlier try
//! stopped, with the checksum taken as the bytes arrive.

use std::fs::{File, OpenOptions};
use std::io::{self, Read as _, Seek as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use bytes::Bytes;
use reqwest::header::{ACCEPT_ENCODING, CONTENT_RANGE, HeaderMap, LOCATION, RANGE};
use reqwest::{Client, Response, StatusCode, Url};
use sha2::{Digest as _, Sha256};
use tokio::sync::mpsc;
use tokio::task::{JoinHandle, spawn_blocking};

use crate::downloads::{DownloadError, Stop};

/// How patient a download is with the network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Patience {
    /// How often in a row it is tried without a single new byte.
    pub tries: u32,
    /// The pause before the second try; each one after it is twice as long.
    pub pause: Duration,
    /// How long the other side may say nothing.
    pub silence: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            tries: 5,
            pause: Duration::from_secs(1),
            silence: Duration::from_secs(60),
        }
    }
}

/// The file to fetch.
pub(crate) struct Wanted<'a> {
    pub url: &'a str,
    pub bytes: u64,
    pub sha256: &'a str,
}

/// The most redirects a download follows. GitHub and Hugging Face send
/// one or two, to the server that has the file.
const REDIRECTS: usize = 5;

/// How many pieces may wait for the disk.
const WAITING: usize = 32;

/// Fetches `wanted` to the file `to`, which may have the start of it, and
/// tells `progress` how many bytes there are. The file is deleted when it is
/// not the one wanted, and kept for another day when the network fails.
pub(crate) async fn fetch(
    client: &Client,
    wanted: &Wanted<'_>,
    to: &Path,
    patience: Patience,
    stop: &mut Stop,
    progress: impl Fn(u64),
) -> Result<(), DownloadError> {
    let mut there = begun(to, wanted.bytes)?;
    let disk = Disk::open(to, there);
    progress(there);
    let mut tries = 0;
    while there < wanted.bytes {
        let before = there;
        let outcome = once(client, wanted, patience, stop, &disk, &mut there, &progress).await;
        let error = match outcome {
            Ok(()) => continue,
            Err(Broken::Off(error)) => error,
            Err(Broken::Disk) => break,
            Err(Broken::For(error)) => {
                // What came so far is worth keeping: it reaches the disk.
                disk.done().await?;
                return Err(error);
            }
        };
        tries = if there > before { 1 } else { tries + 1 };
        if tries >= patience.tries {
            disk.done().await?;
            return Err(error);
        }
        let pause = patience.pause * 2_u32.saturating_pow(tries - 1);
        tokio::select! {
            () = stop.asked() => {
                disk.done().await?;
                return Err(DownloadError::Stopped);
            }
            () = tokio::time::sleep(pause) => {}
        }
    }
    let found = disk.done().await?;
    if found == wanted.sha256 {
        return Ok(());
    }
    std::fs::remove_file(to).map_err(|source| DownloadError::io(to, source))?;
    Err(DownloadError::WrongFile {
        found,
        wanted: wanted.sha256.to_owned(),
    })
}

/// How a try ended before the file was whole.
enum Broken {
    /// The network failed: worth another try.
    Off(DownloadError),
    /// Nothing more can be written; the disk says why.
    Disk,
    /// Another try would end the same.
    For(DownloadError),
}

/// One try, from the byte `there` on.
async fn once(
    client: &Client,
    wanted: &Wanted<'_>,
    patience: Patience,
    stop: &mut Stop,
    disk: &Disk,
    there: &mut u64,
    progress: &impl Fn(u64),
) -> Result<(), Broken> {
    let mut answer = asked(client, wanted.url, patience, stop, *there).await?;
    let status = answer.status();
    let begins = match status {
        StatusCode::PARTIAL_CONTENT => begins_at(answer.headers()),
        // It sends the whole file whatever part was asked for.
        StatusCode::OK => Some(0),
        _ => {
            let error = DownloadError::Refused {
                status: status.as_u16(),
            };
            let passes = status.is_server_error()
                || status == StatusCode::TOO_MANY_REQUESTS
                || status == StatusCode::REQUEST_TIMEOUT;
            return Err(if passes {
                Broken::Off(error)
            } else {
                Broken::For(error)
            });
        }
    };
    match begins {
        Some(at) if at == *there => {}
        Some(0) => {
            disk.write(Piece::Restart).await?;
            *there = 0;
            progress(0);
        }
        _ => {
            return Err(Broken::For(DownloadError::Network {
                reason: "the server sent another part of the file than the one asked for".into(),
            }));
        }
    }
    while let Some(piece) = in_time(patience, stop, next(&mut answer)).await? {
        // What is too long is not the file wanted. The part of it that is
        // kept has another checksum.
        let room = usize::try_from(wanted.bytes - *there).unwrap_or(usize::MAX);
        let piece = piece.slice(..piece.len().min(room));
        *there += piece.len() as u64;
        disk.write(Piece::Bytes(piece)).await?;
        progress(*there);
        if *there == wanted.bytes {
            return Ok(());
        }
    }
    if *there == wanted.bytes {
        return Ok(());
    }
    Err(Broken::Off(DownloadError::Network {
        reason: "the connection ended before the file did".into(),
    }))
}

/// The answer to a request for the file at `url` from the byte `there` on.
///
/// The clients of the gateway follow no redirect to another server, because
/// a header could carry a key there. This request has none, so it is sent on
/// here. An address that began with `https` never becomes one without.
async fn asked(
    client: &Client,
    url: &str,
    patience: Patience,
    stop: &mut Stop,
    there: u64,
) -> Result<Response, Broken> {
    let lost = || {
        Broken::For(DownloadError::Network {
            reason: "the server sent the download to an address that cannot be used".into(),
        })
    };
    let mut url = Url::parse(url).map_err(|_| lost())?;
    for _ in 0..=REDIRECTS {
        let mut request = client.get(url.clone()).header(ACCEPT_ENCODING, "identity");
        if there > 0 {
            request = request.header(RANGE, format!("bytes={there}-"));
        }
        let answer = in_time(patience, stop, request.send()).await?;
        if !answer.status().is_redirection() {
            return Ok(answer);
        }
        let to = answer.headers().get(LOCATION);
        let to = to.and_then(|to| url.join(to.to_str().ok()?).ok());
        let to = to.ok_or_else(lost)?;
        if to.scheme() != "https" && to.scheme() != url.scheme() {
            return Err(lost());
        }
        url = to;
    }
    Err(lost())
}

async fn next(answer: &mut Response) -> reqwest::Result<Option<Bytes>> {
    answer.chunk().await
}

/// What `step` of a call gives, unless the other side is silent for too long
/// or the download is stopped first.
async fn in_time<T>(
    patience: Patience,
    stop: &mut Stop,
    step: impl Future<Output = reqwest::Result<T>>,
) -> Result<T, Broken> {
    let step = tokio::time::timeout(patience.silence, step);
    let reason = tokio::select! {
        biased;
        () = stop.asked() => return Err(Broken::For(DownloadError::Stopped)),
        done = step => match done {
            Ok(Ok(value)) => return Ok(value),
            // Never the address: a redirect may have put a token in it.
            Ok(Err(error)) => said(&error),
            Err(_) => "the server said nothing for too long".to_owned(),
        },
    };
    Err(Broken::Off(DownloadError::Network { reason }))
}

/// What went wrong, in words for the owner.
fn said(error: &reqwest::Error) -> String {
    if error.is_connect() {
        "no connection could be made".to_owned()
    } else if error.is_timeout() {
        "the server did not answer in time".to_owned()
    } else {
        "the connection broke off".to_owned()
    }
}

/// The place in the file where the part that is sent begins.
fn begins_at(headers: &HeaderMap) -> Option<u64> {
    let range = headers.get(CONTENT_RANGE)?.to_str().ok()?;
    let (start, _) = range.strip_prefix("bytes ")?.split_once('-')?;
    start.trim().parse().ok()
}

/// The bytes of an earlier try at `path`; one that is too long is of no use.
fn begun(path: &Path, whole: u64) -> Result<u64, DownloadError> {
    match std::fs::metadata(path) {
        Ok(found) if found.len() <= whole => Ok(found.len()),
        Ok(_) => Ok(0),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(source) => Err(DownloadError::io(path, source)),
    }
}

enum Piece {
    /// The next bytes.
    Bytes(Bytes),
    /// The file begins again.
    Restart,
}

/// The file, written and summed on a thread of its own, so that a slow disk
/// holds up no request.
struct Disk {
    pieces: mpsc::Sender<Piece>,
    writer: JoinHandle<io::Result<String>>,
    path: PathBuf,
}

impl Disk {
    /// The file at `path`, of which the first `there` bytes are kept.
    fn open(path: &Path, there: u64) -> Self {
        let (pieces, waiting) = mpsc::channel(WAITING);
        let to = path.to_owned();
        let writer = spawn_blocking(move || write(&to, there, waiting));
        Self {
            pieces,
            writer,
            path: path.to_owned(),
        }
    }

    async fn write(&self, piece: Piece) -> Result<(), Broken> {
        self.pieces.send(piece).await.map_err(|_| Broken::Disk)
    }

    /// The SHA-256 of the file, in hexadecimal, once all of it is on the
    /// disk.
    async fn done(self) -> Result<String, DownloadError> {
        drop(self.pieces);
        let written = self.writer.await.unwrap_or_else(|error| Err(error.into()));
        written.map_err(|source| DownloadError::io(&self.path, source))
    }
}

fn write(path: &Path, there: u64, mut pieces: mpsc::Receiver<Piece>) -> io::Result<String> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.set_len(there)?;
    let mut sum = sum_of(&mut file)?;
    while let Some(piece) = pieces.blocking_recv() {
        match piece {
            Piece::Bytes(bytes) => {
                file.write_all(&bytes)?;
                sum.update(&bytes);
            }
            Piece::Restart => {
                file.set_len(0)?;
                file.rewind()?;
                sum = Sha256::new();
            }
        }
    }
    file.sync_all()?;
    Ok(sum
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// The sum of all that is in `file`, which is then at its end.
fn sum_of(file: &mut File) -> io::Result<Sha256> {
    let mut sum = Sha256::new();
    let mut piece = vec![0; 1 << 20];
    loop {
        let read = file.read(&mut piece)?;
        if read == 0 {
            return Ok(sum);
        }
        sum.update(&piece[..read]);
    }
}
