//! The gateway's side of the processes that run the models: one for each model
//! in use, started at its first request and ended when nobody has asked it for
//! a while.
//!
//! The speech library ends its program over some damaged files, so the gateway
//! never calls it itself. When such a process ends, the one request it had
//! fails, and the next one starts another.
//!
//! A model answers one request at a time, because each uses every core it may.
//! The others wait their turn. A request that nobody waits for any more, such
//! as one past the deadline of its route, ends its process: it could not be
//! told to stop, and would hold up the next. The few sentences of a
//! [`Host::speak`] are the exception: they are done sooner than the model is
//! loaded again.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bytes::Bytes;
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::process::{Child, Command};
use tokio::sync::OwnedMutexGuard;

use crate::wire::{Answer, Ask, Line, Why, receive, send};

/// The model a request is for, and how to run it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    /// Its name.
    pub model: String,
    /// The folder with its files.
    pub folder: PathBuf,
    /// The threads it may use.
    pub threads: u16,
}

/// What a model heard in a recording.
#[derive(Clone, PartialEq)]
pub struct Heard {
    /// The words.
    pub text: String,
    /// The language, when the model says it.
    pub language: Option<String>,
    /// The length of the recording, in seconds.
    pub seconds: f64,
}

impl std::fmt::Debug for Heard {
    /// Says how long the text is and not what it is.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Heard")
            .field("text", &format_args!("{} bytes", self.text.len()))
            .field("language", &self.language)
            .field("seconds", &self.seconds)
            .finish()
    }
}

/// A text as a model spoke it.
#[derive(Clone, PartialEq, Eq)]
pub struct Spoken {
    /// The sound: one channel of signed 16-bit samples, the smaller byte
    /// first.
    pub pcm: Bytes,
    /// How many samples make a second.
    pub sample_rate: u32,
}

impl std::fmt::Debug for Spoken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Spoken")
            .field("pcm", &format_args!("{} bytes", self.pcm.len()))
            .field("sample_rate", &self.sample_rate)
            .finish()
    }
}

/// Why a model did not answer. No message holds what was said.
#[derive(Debug, Error)]
pub enum HostError {
    /// Its process could not be started.
    #[error("the process that runs the model could not be started: {0}")]
    NotStarted(io::Error),
    /// Its process ended, or said something that makes no sense.
    #[error("the process that runs the model ended")]
    Ended,
    /// The process said that it cannot be done.
    #[error("{message}")]
    Failed {
        /// Whose fault it is.
        why: Why,
        /// The reason in words.
        message: String,
    },
}

/// A process that runs a model, or what stands in for one in a test.
pub struct Process {
    /// Where questions go.
    pub to: Box<dyn AsyncWrite + Send + Unpin>,
    /// Where answers come from.
    pub from: Box<dyn AsyncRead + Send + Unpin>,
    /// The process, which ends when this is dropped.
    pub child: Option<Child>,
}

/// Starts processes that run models.
pub trait Start: Send + Sync {
    /// Starts one, which waits for [`Ask::Open`].
    ///
    /// # Errors
    ///
    /// What the system says.
    fn start(&self) -> io::Result<Process>;
}

/// A program that calls [`worker::run`](crate::worker::run) when it is started
/// with some arguments.
#[derive(Debug, Clone)]
pub struct Program {
    /// Its file.
    pub path: PathBuf,
    /// Its arguments.
    pub args: Vec<OsString>,
}

impl Start for Program {
    fn start(&self) -> io::Result<Process> {
        let mut command = Command::new(&self.path);
        command
            .args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // The library writes warnings there that can hold what was said.
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(NO_WINDOW);
        let mut child = command.spawn()?;
        let gone = || io::Error::other("it has no input or no output");
        Ok(Process {
            to: Box::new(child.stdin.take().ok_or_else(gone)?),
            from: Box::new(child.stdout.take().ok_or_else(gone)?),
            child: Some(child),
        })
    }
}

/// `CREATE_NO_WINDOW`: a gateway in the background has no window, and its
/// processes open none either.
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

/// The models in use. Cloning it is cheap: the clones share one value.
#[derive(Clone)]
pub struct Host(Arc<Shared>);

struct Shared {
    program: Box<dyn Start>,
    desks: Mutex<BTreeMap<String, Desk>>,
}

/// Where the requests for one model queue.
type Desk = Arc<tokio::sync::Mutex<Place>>;

#[derive(Default)]
struct Place {
    open: Option<Open>,
    /// How many requests there have been, to see whether another one came.
    served: u64,
}

/// A process with its model open.
struct Open {
    process: Process,
    wanted: Wanted,
}

impl Host {
    /// Runs models in processes that `program` starts. None is started yet.
    #[must_use]
    pub fn new(program: impl Start + 'static) -> Self {
        Self(Arc::new(Shared {
            program: Box::new(program),
            desks: Mutex::default(),
        }))
    }

    /// Writes down `recording` with the model `wanted`, which stays open for
    /// `keep` after it. `language` is a bare code such as `hi`.
    ///
    /// # Errors
    ///
    /// [`HostError`].
    pub async fn hear(
        &self,
        wanted: &Wanted,
        keep: Duration,
        language: Option<&str>,
        recording: Bytes,
    ) -> Result<Heard, HostError> {
        let ask = Ask::Hear {
            language: language.map(str::to_owned),
        };
        let place = self.turn(wanted).await;
        match self.ask(wanted, keep, &ask, &recording, place).await?.0 {
            Answer::Heard {
                text,
                language,
                seconds,
            } => Ok(Heard {
                text,
                language,
                seconds,
            }),
            _ => Err(HostError::Ended),
        }
    }

    /// Speaks `line` with the model `wanted`, which stays open for `keep` after
    /// it. Once its turn has come it is spoken to its end, also when nobody
    /// waits for it any more.
    ///
    /// # Errors
    ///
    /// [`HostError`].
    pub async fn speak(
        &self,
        wanted: &Wanted,
        keep: Duration,
        line: Line,
    ) -> Result<Spoken, HostError> {
        let place = self.turn(wanted).await;
        let (host, wanted) = (self.clone(), wanted.clone());
        let work = tokio::spawn(async move {
            let ask = Ask::Speak(line);
            host.ask(&wanted, keep, &ask, &[], place).await
        });
        match work.await.map_err(|_| HostError::Ended)?? {
            (Answer::Spoken { sample_rate }, pcm) => Ok(Spoken {
                pcm: pcm.into(),
                sample_rate,
            }),
            _ => Err(HostError::Ended),
        }
    }

    /// Ends the process of `model` once its request is done, so that its files
    /// can be deleted.
    pub async fn let_go(&self, model: &str) {
        self.desk(model).lock().await.open = None;
    }

    /// Waits until the model `wanted` has nothing else to do.
    async fn turn(&self, wanted: &Wanted) -> OwnedMutexGuard<Place> {
        self.desk(&wanted.model).lock_owned().await
    }

    /// Asks the model `wanted` in its `place`, and gives that free.
    async fn ask(
        &self,
        wanted: &Wanted,
        keep: Duration,
        ask: &Ask,
        body: &[u8],
        mut place: OwnedMutexGuard<Place>,
    ) -> Result<(Answer, Vec<u8>), HostError> {
        // It is out of its place while it works. So when nobody waits any more
        // and this is dropped, the process ends with it.
        let there = place.open.take().and_then(|open| open.serving(wanted));
        let mut open = match there {
            Some(open) => open,
            None => self.open(wanted).await?,
        };
        let answer = open.ask(ask, body).await?;
        place.open = Some(open);
        place.served += 1;
        let served = place.served;
        drop(place);
        let desk = self.desk(&wanted.model);
        tokio::spawn(async move {
            tokio::time::sleep(keep).await;
            let mut place = desk.lock().await;
            if place.served == served {
                place.open = None;
            }
        });
        match answer {
            (Answer::Failed { why, message }, _) => Err(HostError::Failed { why, message }),
            answer => Ok(answer),
        }
    }

    /// Starts a process and opens the model `wanted` in it.
    async fn open(&self, wanted: &Wanted) -> Result<Open, HostError> {
        let mut open = Open {
            process: self.0.program.start().map_err(HostError::NotStarted)?,
            wanted: wanted.clone(),
        };
        let ask = Ask::Open {
            model: wanted.model.clone(),
            folder: wanted.folder.clone(),
            threads: wanted.threads,
        };
        match open.ask(&ask, &[]).await?.0 {
            Answer::Open => Ok(open),
            Answer::Failed { why, message } => Err(HostError::Failed { why, message }),
            _ => Err(HostError::Ended),
        }
    }

    fn desk(&self, model: &str) -> Desk {
        let mut desks = self.0.desks.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(desks.entry(model.to_owned()).or_default())
    }
}

impl Open {
    /// Itself, when it runs the model as `wanted` and still runs at all.
    fn serving(mut self, wanted: &Wanted) -> Option<Self> {
        let child = self.process.child.as_mut();
        let ended = child.is_some_and(|child| !matches!(child.try_wait(), Ok(None)));
        (!ended && self.wanted == *wanted).then_some(self)
    }

    async fn ask(&mut self, ask: &Ask, body: &[u8]) -> Result<(Answer, Vec<u8>), HostError> {
        let Process { to, from, .. } = &mut self.process;
        let sent = send(to, ask, body).await;
        match sent {
            Ok(()) => receive(from).await,
            Err(error) => Err(error),
        }
        .map_err(|_| HostError::Ended)
    }
}

impl std::fmt::Debug for Host {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Host").finish_non_exhaustive()
    }
}
