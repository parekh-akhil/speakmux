//! The folder the models of this computer are in.
//!
//! Each model has a folder of its own, named after it, which appears whole or
//! not at all: it is put together in [`PARTIAL`] and then renamed. What came of
//! a download that broke off waits there too.

use std::io;
use std::path::{Path, PathBuf};

use crate::models::{Download, Model, Source};

/// The folder, inside the one of the models, of downloads that are not done.
pub const PARTIAL: &str = ".partial";

/// What is in the folder of a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// Nothing.
    Absent,
    /// Every file, each of its size.
    Whole,
    /// Something, but a file is missing or has another size: someone changed
    /// the folder, or an older speakmux had another version of the model.
    Broken,
}

/// The folder of the models.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shelf {
    folder: PathBuf,
}

impl Shelf {
    /// The models in `folder`, which need not exist.
    #[must_use]
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// The folder.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The folder of `model`, whether it is there or not.
    #[must_use]
    pub fn place(&self, model: &Model) -> PathBuf {
        self.folder.join(model.name)
    }

    /// What there is of `model`. The sizes of its files are compared, not
    /// what is in them: that was done when it was downloaded, and takes
    /// seconds.
    #[must_use]
    pub fn look(&self, model: &Model) -> Found {
        let place = self.place(model);
        if !place.exists() {
            return Found::Absent;
        }
        let whole = model.files.iter().all(|file| {
            std::fs::metadata(place.join(file.name))
                .is_ok_and(|found| found.is_file() && found.len() == file.bytes)
        });
        if whole { Found::Whole } else { Found::Broken }
    }

    /// The bytes that an unfinished download of `model` left.
    #[must_use]
    pub fn begun(&self, model: &Model) -> u64 {
        let downloads = model.source.downloads().iter();
        let left = |download| std::fs::metadata(self.arriving(model, download));
        downloads
            .map(|download| left(download).map_or(0, |found| found.len()))
            .sum()
    }

    /// The bytes that may still be written to the disk the folder is on, or
    /// will be on once it is made. `None` when the system does not say.
    #[must_use]
    pub fn free_bytes(&self) -> Option<u64> {
        let there = self.folder.ancestors().find(|folder| folder.is_dir());
        // A relative folder that is not there yet will be in the current one.
        fs4::available_space(there.unwrap_or(Path::new("."))).ok()
    }

    /// Deletes `model` and what an unfinished download of it left. Whether
    /// there was anything.
    ///
    /// # Errors
    ///
    /// What the system says, for example that a program has a file open.
    pub fn remove(&self, model: &Model) -> io::Result<bool> {
        let place = remove_folder(&self.place(model))?;
        let mut begun = false;
        for download in model.source.downloads() {
            match std::fs::remove_file(self.arriving(model, download)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                gone => begun |= gone.is_ok(),
            }
        }
        let unpacked = remove_folder(&self.unpacked(model))?;
        Ok(place || begun || unpacked)
    }

    /// The folder of downloads that are not done.
    pub(crate) fn partial(&self) -> PathBuf {
        self.folder.join(PARTIAL)
    }

    /// The file of `download`, one of `model`, while it arrives. Its checksum
    /// is in the name, so that a download never goes on from the start of
    /// another version.
    pub(crate) fn arriving(&self, model: &Model, download: &Download) -> PathBuf {
        let start = download.sha256.get(..16).unwrap_or(download.sha256);
        let kind = match model.source {
            Source::Archive(_) => "tar.bz2",
            Source::Files(_) => "part",
        };
        self.partial()
            .join(format!("{}-{start}.{kind}", model.name))
    }

    /// The folder `model` is put together in, before it is renamed.
    pub(crate) fn unpacked(&self, model: &Model) -> PathBuf {
        self.partial().join(model.name)
    }
}

/// Deletes the folder at `path` with all that is in it. Whether it was there.
fn remove_folder(path: &Path) -> io::Result<bool> {
    match std::fs::remove_dir_all(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}
