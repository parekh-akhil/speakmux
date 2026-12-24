//! Recordings of live sessions: what a provider said over a WebSocket, and
//! when it said it in terms of what it was sent.

use std::io;
use std::path::Path;
use std::{fmt, fs};

use serde::{Deserialize, Serialize};

use super::recording::{check_name, invalid_data};
use super::socket::{Act, SocketServer};
use crate::speech::Credential;

/// One message of a recorded session.
///
/// Of what the client sent only the length is kept: that is enough to replay
/// what the provider said at the right moments, and it holds no audio, no
/// setting and no key. Its `Debug` output gives the length of a text.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Frame {
    /// The provider sent a text.
    Said(String),
    /// The provider sent a text as a binary message.
    SaidBinary(String),
    /// The provider closed the session with this code.
    Closed(u16),
    /// The client sent audio, this many bytes.
    HeardAudio(usize),
    /// The client sent a text, this many bytes.
    HeardText(usize),
}

impl fmt::Debug for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Said(text) => write!(f, "Said({} bytes)", text.len()),
            Self::SaidBinary(text) => write!(f, "SaidBinary({} bytes)", text.len()),
            Self::Closed(code) => write!(f, "Closed({code})"),
            Self::HeardAudio(bytes) => write!(f, "HeardAudio({bytes})"),
            Self::HeardText(bytes) => write!(f, "HeardText({bytes})"),
        }
    }
}

fn file(name: &str) -> String {
    format!("{name}.frames.jsonl")
}

/// Reads the session `name` from `dir`: `<name>.frames.jsonl`, one [`Frame`]
/// a line.
///
/// # Errors
///
/// Returns an error of kind `NotFound` when there is no such file,
/// `InvalidInput` when `name` is not a valid recording name, and
/// `InvalidData` when a line is not a frame.
pub fn load_frames(dir: &Path, name: &str) -> io::Result<Vec<Frame>> {
    check_name(name)?;
    let text = fs::read_to_string(dir.join(file(name)))?;
    text.lines()
        .map(|line| {
            serde_json::from_str(line)
                .map_err(|error| invalid_data(format!("{}: not a frame: {error}", file(name))))
        })
        .collect()
}

/// Writes the session `frames` to `dir` as `<name>.frames.jsonl`, creating
/// the folder when needed and replacing an earlier one of that name.
///
/// The texts are stored as they are, so the caller must check that they hold
/// nothing private.
///
/// # Errors
///
/// Returns an error of kind `InvalidInput` when `name` is not a valid
/// recording name, and of kind `InvalidData`, with nothing written, when a
/// text holds `secret` or `secret` is empty. Returns the underlying I/O error
/// when the file cannot be written.
pub fn save_frames(
    dir: &Path,
    name: &str,
    frames: &[Frame],
    secret: &Credential,
) -> io::Result<()> {
    check_name(name)?;
    let secret = secret.expose();
    let mut lines = String::new();
    for frame in frames {
        if let Frame::Said(text) | Frame::SaidBinary(text) = frame
            && (secret.is_empty() || text.contains(secret))
        {
            return Err(invalid_data(format!(
                "the session `{name}` may hold the credential; nothing was saved"
            )));
        }
        lines.push_str(&serde_json::to_string(frame).map_err(io::Error::other)?);
        lines.push('\n');
    }
    fs::create_dir_all(dir)?;
    fs::write(dir.join(file(name)), lines)
}

/// What a server does to play `frames`: it says what the provider said once
/// it was sent as much as the provider had been.
fn acts(frames: &[Frame]) -> Vec<Act> {
    let (mut audio, mut texts) = (0, 0);
    let mut acts = Vec::new();
    for frame in frames {
        match frame {
            Frame::HeardAudio(bytes) => audio += bytes,
            Frame::HeardText(_) => texts += 1,
            said => {
                acts.push(Act::Heard(audio));
                acts.push(Act::Texts(texts));
                acts.push(match said {
                    Frame::Said(text) => Act::Say(text.clone()),
                    Frame::SaidBinary(text) => Act::SayBinary(text.clone()),
                    Frame::Closed(code) => Act::Close(*code),
                    Frame::HeardAudio(_) | Frame::HeardText(_) => continue,
                });
            }
        }
    }
    acts
}

/// Starts a server that replays the session `name` from the folder `dir`.
///
/// # Panics
///
/// Panics when the session cannot be loaded; the message names it, the
/// folder and the cause.
pub async fn replay_session(dir: impl AsRef<Path>, name: &str) -> SocketServer {
    let dir = dir.as_ref();
    match load_frames(dir, name) {
        Ok(frames) => SocketServer::play(&[], acts(&frames)).await,
        Err(error) => panic!(
            "cannot load the session `{name}` from {}: {error}",
            dir.display()
        ),
    }
}
