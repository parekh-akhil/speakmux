//! Taking the files of a model out of its archive.
//!
//! No path from the archive is used: a file is taken when its path there is
//! exactly one of those of the model, and gets the name the model gives it.
//! Links and all else are passed over.

use std::fs::File;
use std::io::{self, BufReader, Read, Write as _};
use std::path::Path;

use bzip2::read::MultiBzDecoder;
use tar::Archive;

use crate::downloads::{DownloadError, Stop};
use crate::models::{Model, ModelFile};

/// Takes the files of `model` out of `archive` into the folder `to`, which is
/// made anew. It returns once they are on the disk.
pub(crate) fn unpack(
    model: &Model,
    archive: &Path,
    to: &Path,
    stop: &Stop,
) -> Result<(), DownloadError> {
    if to.exists() {
        std::fs::remove_dir_all(to).map_err(|source| DownloadError::io(to, source))?;
    }
    std::fs::create_dir_all(to).map_err(|source| DownloadError::io(to, source))?;
    let packed = File::open(archive).map_err(|source| DownloadError::io(archive, source))?;
    let packed = Stoppable { file: packed, stop };
    let mut tar = Archive::new(MultiBzDecoder::new(BufReader::new(packed)));
    let unreadable = |error| unreadable(&error, stop);
    let mut missing: Vec<&ModelFile> = model.files.iter().collect();
    for entry in tar.entries().map_err(unreadable)? {
        let mut entry = entry.map_err(unreadable)?;
        let path = entry.path_bytes();
        let Some(place) = missing
            .iter()
            .position(|file| *path == *file.packed.as_bytes())
        else {
            continue;
        };
        let file = missing.swap_remove(place);
        if !entry.header().entry_type().is_file() || entry.size() != file.bytes {
            return Err(DownloadError::Archive {
                reason: format!("`{}` in it is not the file expected", file.packed),
            });
        }
        copy(&mut entry, &to.join(file.name), file.bytes, stop)?;
        if missing.is_empty() {
            return Ok(());
        }
    }
    Err(DownloadError::Archive {
        reason: format!(
            "it has no `{}`",
            missing.first().map_or("", |file| file.packed)
        ),
    })
}

/// The archive, which cannot be read any more once the download is stopped:
/// also not while a large file that nobody needs is passed over.
struct Stoppable<'a> {
    file: File,
    stop: &'a Stop,
}

impl Read for Stoppable<'_> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.stop.is_asked() {
            return Err(io::Error::other("the download was stopped"));
        }
        self.file.read(into)
    }
}

/// Why the archive could not be read.
fn unreadable(error: &io::Error, stop: &Stop) -> DownloadError {
    if stop.is_asked() {
        return DownloadError::Stopped;
    }
    DownloadError::Archive {
        reason: format!("it cannot be read: {error}"),
    }
}

/// Copies the `bytes` of `from` to a new file at `path`.
fn copy(from: &mut impl Read, path: &Path, bytes: u64, stop: &Stop) -> Result<(), DownloadError> {
    let written = |source| DownloadError::io(path, source);
    let mut file = File::create_new(path).map_err(written)?;
    let mut piece = vec![0; 1 << 20];
    let mut left = bytes;
    while left > 0 {
        let read = from
            .read(&mut piece)
            .map_err(|error| unreadable(&error, stop))?;
        if read == 0 {
            return Err(DownloadError::Archive {
                reason: "it ends in the middle of a file".into(),
            });
        }
        file.write_all(&piece[..read]).map_err(written)?;
        left = left.saturating_sub(read as u64);
    }
    file.sync_all().map_err(written)
}
