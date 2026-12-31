//! Downloads of models: one after the other, each going on by itself until
//! it is done, fails or is stopped.
//!
//! A download starts only when it is asked for, with the name of the licence
//! that was agreed to. [`Downloads`] lives as long as the program and is told
//! the folder and the HTTP client with every call, so a change of the
//! settings needs no new one.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs::{File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use thiserror::Error;
use tokio::sync::watch;
use tokio::task::{JoinHandle, spawn_blocking};

pub use crate::fetch::Patience;
use crate::fetch::{Wanted, fetch};
use crate::models::{Download, MODELS, Model, RELEASES, Source};
use crate::shelf::{Found, Shelf};
use crate::unpack::unpack;

/// The room that is left on the disk after a download, in bytes.
const SPARE: u64 = 200_000_000;

/// The file in [`PARTIAL`](crate::shelf::PARTIAL) that the program that
/// downloads holds locked.
const LOCK: &str = "lock";

/// The models that can be downloaded, and from where.
#[derive(Debug, Clone)]
pub struct Catalogue {
    /// The models.
    pub models: &'static [Model],
    /// The address before the path of each archive.
    pub releases: Cow<'static, str>,
    /// How patient a download is with the network.
    pub patience: Patience,
}

impl Default for Catalogue {
    fn default() -> Self {
        Self {
            models: MODELS,
            releases: Cow::Borrowed(RELEASES),
            patience: Patience::default(),
        }
    }
}

impl Catalogue {
    /// The whole address of `download`, one of `model`.
    fn address(&self, model: &Model, download: &Download) -> Cow<'static, str> {
        match model.source {
            Source::Archive(_) => format!("{}/{}", self.releases, download.from).into(),
            Source::Files(_) => download.from.into(),
        }
    }
}

/// Where a model stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// It is not on this computer. An unfinished download may have left the
    /// first `begun` bytes of it.
    Absent {
        /// Those bytes.
        begun: u64,
    },
    /// Its download waits for another one.
    Waiting,
    /// It is being downloaded.
    Downloading {
        /// The bytes of it that are there.
        received: u64,
    },
    /// It has arrived and is being unpacked.
    Unpacking,
    /// It can be used.
    Ready,
    /// A file of it is missing or has another size, so it cannot be used.
    /// Another download puts it right.
    Broken,
    /// The last download failed.
    Failed {
        /// Why, in a sentence without a full stop.
        reason: String,
        /// The bytes of it that are there, from which the next try goes on.
        begun: u64,
    },
}

/// Why a download failed.
#[derive(Debug, Error)]
pub enum DownloadError {
    /// The disk has too little room.
    #[error(
        "the disk has {} free and the download needs {}",
        megabytes(*.free),
        megabytes(*.needed)
    )]
    NoRoom {
        /// The bytes needed.
        needed: u64,
        /// The bytes there are.
        free: u64,
    },
    /// The network failed, as often as it was tried.
    #[error("the download broke off: {reason}")]
    Network {
        /// What went wrong the last time.
        reason: String,
    },
    /// The server refused.
    #[error("the server refused the download with status {status}")]
    Refused {
        /// Its status.
        status: u16,
    },
    /// The file is not the one speakmux was tried with.
    #[error(
        "the file that came is not the one speakmux expects, so it was not kept: its SHA-256 is \
         {found} and should be {wanted}"
    )]
    WrongFile {
        /// The checksum it has.
        found: String,
        /// The checksum it should have.
        wanted: String,
    },
    /// The archive has the right checksum and not the files expected.
    #[error("the archive is of no use: {reason}")]
    Archive {
        /// Why.
        reason: String,
    },
    /// Another program downloads to the same folder.
    #[error("another speakmux downloads to the same folder now")]
    Busy,
    /// A file or folder could not be read or written.
    #[error("{path}: {source}")]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// What the system says.
        source: io::Error,
    },
    /// Its owner stopped it.
    #[error("it was stopped")]
    Stopped,
}

impl DownloadError {
    pub(crate) fn io(path: &Path, source: io::Error) -> Self {
        Self::Io {
            path: path.to_owned(),
            source,
        }
    }
}

/// `bytes` as megabytes of a million, as disks and downloads are sold.
#[must_use]
pub fn megabytes(bytes: u64) -> String {
    format!("{} MB", bytes.div_ceil(1_000_000))
}

/// The downloads of this program. Cloning it is cheap: the clones share one
/// value.
#[derive(Debug, Clone)]
pub struct Downloads(Arc<Shared>);

#[derive(Debug)]
struct Shared {
    catalogue: Catalogue,
    /// The downloads that were asked for and are not done, and those that
    /// failed.
    jobs: Mutex<BTreeMap<&'static str, Job>>,
    /// Held by the one that downloads.
    turn: tokio::sync::Mutex<()>,
}

#[derive(Debug)]
struct Job {
    at: At,
    /// Set to `true` to stop it.
    stop: watch::Sender<bool>,
    task: Option<JoinHandle<()>>,
}

/// How far a download is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum At {
    Waiting,
    Downloading(u64),
    Unpacking,
    Failed(String),
}

/// Whether a download is to stop.
#[derive(Debug, Clone)]
pub(crate) struct Stop(watch::Receiver<bool>);

impl Stop {
    /// Completes when it is to stop.
    pub(crate) async fn asked(&mut self) {
        // The sender is kept while the download runs, so an error means that
        // nobody waits for it any more.
        let _ = self.0.wait_for(|stop| *stop).await;
    }

    /// Whether it is to stop now.
    pub(crate) fn is_asked(&self) -> bool {
        *self.0.borrow()
    }
}

impl Downloads {
    /// The downloads of `catalogue`; none has begun.
    #[must_use]
    pub fn new(catalogue: Catalogue) -> Self {
        Self(Arc::new(Shared {
            catalogue,
            jobs: Mutex::default(),
            turn: tokio::sync::Mutex::default(),
        }))
    }

    /// The models that can be downloaded.
    #[must_use]
    pub fn models(&self) -> &'static [Model] {
        self.0.catalogue.models
    }

    /// The model with the name `name`.
    #[must_use]
    pub fn model(&self, name: &str) -> Option<&'static Model> {
        self.models().iter().find(|model| model.name == name)
    }

    /// Where `model` stands, with its files on `shelf`.
    #[must_use]
    pub fn standing(&self, shelf: &Shelf, model: &Model) -> Standing {
        // A failed download may have been put right by another program.
        let found = shelf.look(model);
        match self.0.at(model) {
            Some(At::Waiting) => Standing::Waiting,
            Some(At::Downloading(received)) => Standing::Downloading { received },
            Some(At::Unpacking) => Standing::Unpacking,
            Some(At::Failed(reason)) if found != Found::Whole => Standing::Failed {
                reason,
                begun: shelf.begun(model),
            },
            _ => match found {
                Found::Absent => Standing::Absent {
                    begun: shelf.begun(model),
                },
                Found::Whole => Standing::Ready,
                Found::Broken => Standing::Broken,
            },
        }
    }

    /// Starts the download of `model` to `shelf` with `client`, unless it runs
    /// or the model is there. [`standing`](Self::standing) then says how far
    /// it is. Whoever calls this has asked the owner about the licence.
    ///
    /// It must be called in a Tokio runtime, and ends with that runtime.
    pub fn start(&self, shelf: &Shelf, model: &'static Model, client: reqwest::Client) {
        let mut jobs = self.0.jobs();
        let runs = jobs
            .get(model.name)
            .is_some_and(|job| !matches!(job.at, At::Failed(_)));
        if runs || shelf.look(model) == Found::Whole {
            return;
        }
        let (stop, asked) = watch::channel(false);
        let (shared, shelf) = (Arc::clone(&self.0), shelf.clone());
        let task = tokio::spawn(async move {
            let outcome = shared.download(&shelf, model, &client, Stop(asked)).await;
            let mut jobs = shared.jobs();
            match outcome {
                Ok(()) | Err(DownloadError::Stopped) => {
                    jobs.remove(model.name);
                }
                Err(error) => {
                    if let Some(job) = jobs.get_mut(model.name) {
                        job.at = At::Failed(error.to_string());
                    }
                }
            }
        });
        let job = Job {
            at: At::Waiting,
            stop,
            task: Some(task),
        };
        jobs.insert(model.name, job);
    }

    /// Stops every download and keeps what came of it, so that a later one goes
    /// on from there. For a program that ends.
    pub fn halt(&self) {
        for job in self.0.jobs().values() {
            let _ = job.stop.send(true);
        }
    }

    /// Stops the download of `model`, if one runs, and deletes all there is of
    /// it on `shelf`. Whether there was anything.
    ///
    /// # Errors
    ///
    /// The file or folder that could not be deleted, and what the system says.
    pub async fn remove(
        &self,
        shelf: &Shelf,
        model: &'static Model,
    ) -> Result<bool, DownloadError> {
        let task = self.0.jobs().get_mut(model.name).and_then(|job| {
            let _ = job.stop.send(true);
            job.task.take()
        });
        let ran = task.is_some();
        if let Some(task) = task {
            // It ends by itself soon, and only then lets go of its files.
            let _ = task.await;
        }
        let (shelf, place) = (shelf.clone(), shelf.place(model));
        let removed = spawn_blocking(move || shelf.remove(model))
            .await
            .unwrap_or_else(|error| Err(error.into()));
        self.0.jobs().remove(model.name);
        Ok(removed.map_err(|source| DownloadError::io(&place, source))? || ran)
    }
}

impl Shared {
    fn jobs(&self) -> MutexGuard<'_, BTreeMap<&'static str, Job>> {
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn at(&self, model: &Model) -> Option<At> {
        self.jobs().get(model.name).map(|job| job.at.clone())
    }

    fn set(&self, model: &Model, at: At) {
        if let Some(job) = self.jobs().get_mut(model.name) {
            job.at = at;
        }
    }

    /// One download from its turn to its end.
    async fn download(
        &self,
        shelf: &Shelf,
        model: &'static Model,
        client: &reqwest::Client,
        mut stop: Stop,
    ) -> Result<(), DownloadError> {
        let _turn = tokio::select! {
            biased;
            () = stop.asked() => return Err(DownloadError::Stopped),
            turn = self.turn.lock() => turn,
        };
        self.set(model, At::Downloading(shelf.begun(model)));
        let prepared = shelf.clone();
        let _lock = blocking(move || prepare(&prepared, model)).await?;
        let patience = self.catalogue.patience;
        let mut before = 0;
        for download in model.source.downloads() {
            let url = self.catalogue.address(model, download);
            let wanted = Wanted {
                url: &url,
                bytes: download.bytes,
                sha256: download.sha256,
            };
            let to = shelf.arriving(model, download);
            let progress = |received| self.set(model, At::Downloading(before + received));
            fetch(client, &wanted, &to, patience, &mut stop, progress).await?;
            before += download.bytes;
        }
        self.set(model, At::Unpacking);
        let shelf = shelf.clone();
        blocking(move || settle(&shelf, model, &stop)).await
    }
}

/// Runs `work` where it may keep a thread busy.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, DownloadError> + Send + 'static,
) -> Result<T, DownloadError> {
    spawn_blocking(work).await.unwrap_or_else(|error| {
        Err(DownloadError::Io {
            path: PathBuf::new(),
            source: error.into(),
        })
    })
}

/// Makes the folders for `model` and sees that there is room. The lock that
/// it gives keeps other programs out while it lives.
fn prepare(shelf: &Shelf, model: &Model) -> Result<File, DownloadError> {
    let partial = shelf.partial();
    std::fs::create_dir_all(&partial).map_err(|source| DownloadError::io(&partial, source))?;
    let path = partial.join(LOCK);
    let lock = File::create(&path).map_err(|source| DownloadError::io(&path, source))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Err(DownloadError::Busy),
        // A disk that knows no locks, as some of a network, has to do without.
        Err(TryLockError::Error(_)) => {}
    }
    let whole = model.download_bytes();
    let begun = shelf.begun(model).min(whole);
    let unpacked = match model.source {
        Source::Archive(_) => model.disk_bytes(),
        // They are only renamed.
        Source::Files(_) => 0,
    };
    let needed = whole - begun + unpacked + SPARE;
    match shelf.free_bytes() {
        Some(free) if free < needed => Err(DownloadError::NoRoom { needed, free }),
        _ => Ok(lock),
    }
}

/// Puts the folder of `model` together from what came, and in its place.
fn settle(shelf: &Shelf, model: &Model, stop: &Stop) -> Result<(), DownloadError> {
    let (unpacked, place) = (shelf.unpacked(model), shelf.place(model));
    empty(&unpacked)?;
    match model.source {
        Source::Archive(archive) => {
            let archive = shelf.arriving(model, &archive);
            if let Err(error) = unpack(model, &archive, &unpacked, stop) {
                // The archive has the right checksum, so another try could only
                // fail for another reason: it stays, and what was unpacked goes.
                let _ = std::fs::remove_dir_all(&unpacked);
                return Err(error);
            }
            put(&unpacked, &place)?;
            std::fs::remove_file(&archive).map_err(|source| DownloadError::io(&archive, source))
        }
        Source::Files(downloads) => {
            for (download, file) in downloads.iter().zip(model.files) {
                let came = shelf.arriving(model, download);
                std::fs::rename(&came, unpacked.join(file.name))
                    .map_err(|source| DownloadError::io(&came, source))?;
            }
            put(&unpacked, &place)
        }
    }
}

/// Makes the folder at `path` anew.
fn empty(path: &Path) -> Result<(), DownloadError> {
    if path.exists() {
        std::fs::remove_dir_all(path).map_err(|source| DownloadError::io(path, source))?;
    }
    std::fs::create_dir_all(path).map_err(|source| DownloadError::io(path, source))
}

/// Puts the whole folder `from` in the place of what is at `to`.
fn put(from: &Path, to: &Path) -> Result<(), DownloadError> {
    if to.exists() {
        std::fs::remove_dir_all(to).map_err(|source| DownloadError::io(to, source))?;
    }
    std::fs::rename(from, to).map_err(|source| DownloadError::io(to, source))
}
