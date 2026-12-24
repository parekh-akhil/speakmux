//! `cargo xtask local-engine`: fetches the speech library that the feature
//! `local-speech` links into the gateway.
//!
//! The makers of sherpa-onnx publish it ready-made for each system. The build
//! script of their Rust crate would download it too, but checks nothing. This
//! command compares it with the SHA-256 written here, and `.cargo/config.toml`
//! tells the build script to take it from the folder this command fills.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};
use speakmux_core::speech::http_client_from;
use thiserror::Error;

/// Where the makers publish the library.
const RELEASE: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4";

/// The folder of the repository the library goes to. `.cargo/config.toml`
/// names it too.
pub const FOLDER: &str = ".local-engine";

/// How often a download is tried.
const TRIES: u32 = 3;

/// The library for one system, as it is packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Archive {
    /// The system, as [`std::env::consts::OS`] names it.
    pub os: &'static str,
    /// The processor, as [`std::env::consts::ARCH`] names it.
    pub arch: &'static str,
    /// The name of the file.
    pub name: &'static str,
    /// Its SHA-256, in hexadecimal.
    pub sha256: &'static str,
}

/// The library for every system speakmux is built for. The checksums are those
/// of `checksum.txt` of the release, read on 2026-12-24.
pub const ARCHIVES: [Archive; 6] = [
    Archive {
        os: "linux",
        arch: "x86_64",
        name: "sherpa-onnx-v2.0.4-linux-x64-static-lib.tar.bz2",
        sha256: "26b2dcc7d07885bf3d0662c656bd6f8bdd24f83dad024fead68b1571aba052ed",
    },
    Archive {
        os: "linux",
        arch: "aarch64",
        name: "sherpa-onnx-v2.0.4-linux-aarch64-static-lib.tar.bz2",
        sha256: "c0bf26fb6bee71201992fed8b331d5788041f95c5a38697f10d4926787502916",
    },
    Archive {
        os: "macos",
        arch: "x86_64",
        name: "sherpa-onnx-v2.0.4-osx-x64-static-lib.tar.bz2",
        sha256: "70a47de34c8a1708d80720940b3f197fefef690fd6837e1cbb1772527041a9a2",
    },
    Archive {
        os: "macos",
        arch: "aarch64",
        name: "sherpa-onnx-v2.0.4-osx-arm64-static-lib.tar.bz2",
        sha256: "9ad41dac6b0dec78a6750a494eb596c9eadce91e0f232bfe1b361b1ced7cd25e",
    },
    Archive {
        os: "windows",
        arch: "x86_64",
        name: "sherpa-onnx-v2.0.4-win-x64-static-MT-Release-lib.tar.bz2",
        sha256: "e20324f24f74efd6977b7b17bd21f0304e019c49f57f03fc81b40302c29a2be3",
    },
    Archive {
        os: "windows",
        arch: "aarch64",
        name: "sherpa-onnx-v2.0.4-win-arm64-static-MT-Release-lib.tar.bz2",
        sha256: "dac9004b09269b4f529e011a3db311b0d4305a72468d764d817a43b2ac8f5a2a",
    },
];

/// Why the library is not there.
#[derive(Debug, Error)]
pub enum LocalEngineError {
    /// It is not published for this system.
    #[error("there is no speech library for {os} on {arch}; build without `local-speech`")]
    NoLibrary {
        /// The system.
        os: String,
        /// The processor.
        arch: String,
    },
    /// The download failed, each time it was tried.
    #[error("{name} could not be downloaded: {reason}")]
    Download {
        /// The name of the file.
        name: String,
        /// What went wrong the last time.
        reason: String,
    },
    /// The file is not the one speakmux was checked with.
    #[error(
        "{name} is not the file speakmux expects, so it was not kept: its SHA-256 is {found} and \
         should be {wanted}"
    )]
    WrongFile {
        /// The name of the file.
        name: String,
        /// The checksum it has.
        found: String,
        /// The checksum it should have.
        wanted: String,
    },
    /// A file or folder could not be read or written.
    #[error("{path}: {source}")]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// What the system says.
        source: io::Error,
    },
}

/// The library for the system `os` on the processor `arch`.
#[must_use]
pub fn archive_for(os: &str, arch: &str) -> Option<&'static Archive> {
    ARCHIVES
        .iter()
        .find(|archive| archive.os == os && archive.arch == arch)
}

/// Puts the library for this computer in [`FOLDER`] of `repo_root`, unless it
/// is there already, and says so on `out`.
///
/// # Errors
///
/// What [`ensure`] gives, and [`LocalEngineError::NoLibrary`].
pub fn fetch(repo_root: &Path, out: &mut impl Write) -> Result<(), LocalEngineError> {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let archive = archive_for(os, arch).ok_or_else(|| LocalEngineError::NoLibrary {
        os: os.to_owned(),
        arch: arch.to_owned(),
    })?;
    ensure(&repo_root.join(FOLDER), RELEASE, archive, out)
}

/// Puts `archive` in `folder`, from below the address `release`, unless the
/// right file is there already. A file that is there is checked again, and
/// replaced when it is another one.
///
/// # Errors
///
/// [`LocalEngineError::Download`] after three tries,
/// [`LocalEngineError::WrongFile`] when what came is not the file wanted, which
/// is then not kept, and [`LocalEngineError::Io`].
pub fn ensure(
    folder: &Path,
    release: &str,
    archive: &Archive,
    out: &mut impl Write,
) -> Result<(), LocalEngineError> {
    let path = folder.join(archive.name);
    let said = |result: io::Result<()>| result.map_err(|source| at(Path::new("output"), source));
    if path.is_file() && checksum(&path)? == archive.sha256 {
        return said(writeln!(
            out,
            "{} is there and has the right checksum",
            archive.name
        ));
    }
    fs::create_dir_all(folder).map_err(|source| at(folder, source))?;
    said(writeln!(out, "downloading {release}/{}", archive.name))?;
    let part = folder.join(format!("{}.part", archive.name));
    download(&format!("{release}/{}", archive.name), &part, archive.name)?;
    let found = checksum(&part)?;
    if found != archive.sha256 {
        fs::remove_file(&part).map_err(|source| at(&part, source))?;
        return Err(LocalEngineError::WrongFile {
            name: archive.name.to_owned(),
            found,
            wanted: archive.sha256.to_owned(),
        });
    }
    fs::rename(&part, &path).map_err(|source| at(&path, source))?;
    said(writeln!(
        out,
        "{} has the right checksum. Build with `--features local-speech`",
        archive.name
    ))
}

/// Downloads `url` to the file `to`, trying again when it fails.
fn download(url: &str, to: &Path, name: &str) -> Result<(), LocalEngineError> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|source| at(to, source))?;
    let mut reason = String::new();
    for _ in 0..TRIES {
        match runtime.block_on(download_once(url, to))? {
            Ok(()) => return Ok(()),
            Err(why) => reason = why,
        }
    }
    Err(LocalEngineError::Download {
        name: name.to_owned(),
        reason,
    })
}

/// One try. The inner error is one of the network, worth another try; the
/// outer one is one of the disk.
async fn download_once(url: &str, to: &Path) -> Result<Result<(), String>, LocalEngineError> {
    let client = http_client_from(
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(60)),
    );
    let client = match client {
        Ok(client) => client,
        Err(error) => return Ok(Err(error.to_string())),
    };
    let answer = client.get(url).send().await;
    let mut answer = match answer.and_then(reqwest::Response::error_for_status) {
        Ok(answer) => answer,
        Err(error) => return Ok(Err(error.without_url().to_string())),
    };
    let mut file = File::create(to).map_err(|source| at(to, source))?;
    loop {
        match answer.chunk().await {
            Ok(Some(piece)) => file.write_all(&piece).map_err(|source| at(to, source))?,
            Ok(None) => return Ok(Ok(())),
            Err(error) => return Ok(Err(error.without_url().to_string())),
        }
    }
}

/// The SHA-256 of the file at `path`, in hexadecimal.
fn checksum(path: &Path) -> Result<String, LocalEngineError> {
    let mut file = File::open(path).map_err(|source| at(path, source))?;
    let mut hasher = Sha256::new();
    let mut piece = vec![0; 1 << 20];
    loop {
        let read = file.read(&mut piece).map_err(|source| at(path, source))?;
        if read == 0 {
            break;
        }
        hasher.update(&piece[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn at(path: &Path, source: io::Error) -> LocalEngineError {
    LocalEngineError::Io {
        path: path.to_owned(),
        source,
    }
}
