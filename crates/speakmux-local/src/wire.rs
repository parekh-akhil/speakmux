//! What the gateway and the process that runs a model say to each other, over
//! that process's standard input and output.
//!
//! A message is a head in JSON and a body of bytes, with the length of each
//! before them, as four bytes each, the smallest first. Both sides are the
//! same program, so there is no version to agree on.

use std::io::{self, Read, Write};
use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};

/// The longest head, in bytes. A transcript of two hours fits many times.
const LONGEST_HEAD: usize = 16 << 20;

/// The longest body, in bytes: more than any recording the gateway takes.
const LONGEST_BODY: usize = 1 << 30;

/// What the gateway asks. The first is always [`Ask::Open`].
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ask {
    /// Open a model, to run on some threads.
    Open {
        /// Its name.
        model: String,
        /// Its folder.
        folder: PathBuf,
        /// The threads.
        threads: u16,
    },
    /// Write down the recording that is the body.
    Hear {
        /// The language spoken, as a bare code such as `hi`, when it is known.
        language: Option<String>,
    },
    /// Speak a text.
    Speak(Line),
}

/// A text to speak, and how.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    /// The words: a few sentences, because the answer comes when all of them
    /// are spoken.
    pub text: String,
    /// The number of the voice, from 0.
    pub voice: u32,
    /// The language, as a bare code such as `hi`, or [`ANY_LANGUAGE`].
    pub language: String,
    /// How many times as fast as usual.
    pub speed: f32,
}

/// The language of a [`Line`] whose language nobody named: the model reads the
/// text as it finds it.
pub const ANY_LANGUAGE: &str = "na";

impl std::fmt::Debug for Ask {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open { model, .. } => write!(f, "Open({model})"),
            Self::Hear { language } => write!(f, "Hear({language:?})"),
            Self::Speak(line) => line.fmt(f),
        }
    }
}

impl std::fmt::Debug for Line {
    /// Says how long the text is and not what it is.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Line")
            .field("text", &format_args!("{} bytes", self.text.len()))
            .field("voice", &self.voice)
            .field("language", &self.language)
            .field("speed", &self.speed)
            .finish()
    }
}

/// What the process answers, one answer to each question.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// The model is open.
    Open,
    /// What the recording says.
    Heard {
        /// The words.
        text: String,
        /// The language, when the model says it.
        language: Option<String>,
        /// The length of the recording.
        seconds: f64,
    },
    /// The text is spoken. The body is the sound: one channel of signed 16-bit
    /// samples, the smaller byte first.
    Spoken {
        /// How many samples make a second.
        sample_rate: u32,
    },
    /// It cannot be done.
    Failed {
        /// Whose fault it is.
        why: Why,
        /// The reason in words, with nothing of what was said.
        message: String,
    },
}

impl std::fmt::Debug for Answer {
    /// Says how long a text is and not what it is.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open => f.write_str("Open"),
            Self::Heard { text, .. } => write!(f, "Heard({} bytes)", text.len()),
            Self::Spoken { sample_rate } => write!(f, "Spoken({sample_rate} Hz)"),
            Self::Failed { why, message } => write!(f, "Failed({why:?}, {message})"),
        }
    }
}

/// What kept a question from an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// The recording has a format that is not read.
    Format,
    /// The recording cannot be read.
    Recording,
    /// The recording is too long.
    TooLong,
    /// The model.
    Model,
}

/// Sends `head` and `body` to `to`.
pub(crate) async fn send(
    to: &mut (impl AsyncWrite + Unpin),
    head: &impl Serialize,
    body: &[u8],
) -> io::Result<()> {
    to.write_all(&lengths(&serde_json::to_vec(head)?, body)?)
        .await?;
    to.write_all(body).await?;
    to.flush().await
}

/// The next message from `from`.
pub(crate) async fn receive<T: DeserializeOwned>(
    from: &mut (impl AsyncRead + Unpin),
) -> io::Result<(T, Vec<u8>)> {
    let mut lengths = [0; 8];
    from.read_exact(&mut lengths).await?;
    let (mut head, mut body) = rooms(lengths)?;
    from.read_exact(&mut head).await?;
    from.read_exact(&mut body).await?;
    Ok((serde_json::from_slice(&head)?, body))
}

/// [`send`], for the process, which waits for one thing at a time.
#[cfg_attr(not(feature = "engine"), allow(dead_code))]
pub(crate) fn write(to: &mut impl Write, head: &impl Serialize, body: &[u8]) -> io::Result<()> {
    to.write_all(&lengths(&serde_json::to_vec(head)?, body)?)?;
    to.write_all(body)?;
    to.flush()
}

/// [`receive`], for the process: `None` when the gateway has gone.
#[cfg_attr(not(feature = "engine"), allow(dead_code))]
pub(crate) fn read<T: DeserializeOwned>(from: &mut impl Read) -> io::Result<Option<(T, Vec<u8>)>> {
    let mut lengths = [0; 8];
    match from.read_exact(&mut lengths) {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        read => read?,
    }
    let (mut head, mut body) = rooms(lengths)?;
    from.read_exact(&mut head)?;
    from.read_exact(&mut body)?;
    Ok(Some((serde_json::from_slice(&head)?, body)))
}

/// The lengths of `head` and `body`, and then `head`.
fn lengths(head: &[u8], body: &[u8]) -> io::Result<Vec<u8>> {
    let length = |bytes: &[u8], most: usize| {
        let fits = u32::try_from(bytes.len())
            .ok()
            .filter(|_| bytes.len() <= most);
        fits.ok_or_else(|| io::Error::other("a message is too long"))
    };
    let mut start = Vec::with_capacity(8 + head.len());
    start.extend(length(head, LONGEST_HEAD)?.to_le_bytes());
    start.extend(length(body, LONGEST_BODY)?.to_le_bytes());
    start.extend(head);
    Ok(start)
}

/// Room for a head and a body with these `lengths`.
fn rooms(lengths: [u8; 8]) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let [a, b, c, d, e, f, g, h] = lengths;
    let room = |bytes: [u8; 4], most: usize| {
        let length = usize::try_from(u32::from_le_bytes(bytes)).unwrap_or(usize::MAX);
        if length > most {
            return Err(io::Error::other("a message is too long"));
        }
        Ok(vec![0; length])
    };
    Ok((
        room([a, b, c, d], LONGEST_HEAD)?,
        room([e, f, g, h], LONGEST_BODY)?,
    ))
}
