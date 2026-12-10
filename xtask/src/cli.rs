//! The `cargo xtask` command line: its arguments and the commands they run.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::check::{Finding, load_valid};
use crate::generate::{GenerateError, check_fresh, write};

/// Repository maintenance commands for speakmux.
#[derive(Debug, Parser)]
#[command(name = "xtask")]
pub struct Cli {
    /// Repository to work on. Defaults to the repository this xtask was built from.
    #[arg(long, global = true, value_name = "PATH")]
    pub repo_root: Option<PathBuf>,
    /// The command to run.
    #[command(subcommand)]
    pub command: Command,
}

/// One `cargo xtask` subcommand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Subcommand)]
pub enum Command {
    /// Check every provider manifest and its tests against the repository rules.
    CheckManifests,
    /// Generate PROVIDERS.md from the provider manifests.
    GenProviders {
        /// Fail instead of writing when PROVIDERS.md is not up to date.
        #[arg(long)]
        check: bool,
    },
}

/// The repository this xtask was built from: the parent of the `xtask` crate.
#[must_use]
pub fn default_repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Runs `command` against the repository at `repo_root`.
///
/// Reports go to `out` (`N manifests ok`, or one `path: message` line per
/// finding, with the path relative to `repo_root`), and other errors go to
/// `err`. Returns [`ExitCode::SUCCESS`] when the command passes, and
/// [`ExitCode::FAILURE`] when it finds a problem, cannot read or write a file,
/// or cannot write its report.
pub fn run(
    repo_root: &Path,
    command: Command,
    out: &mut impl Write,
    err: &mut impl Write,
) -> ExitCode {
    let result = match command {
        Command::CheckManifests => check_manifests(repo_root, out),
        Command::GenProviders { check } => gen_providers(repo_root, check, out, err),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) | Err(_) => ExitCode::FAILURE,
    }
}

fn check_manifests(repo_root: &Path, out: &mut impl Write) -> io::Result<bool> {
    match load_valid(repo_root) {
        Ok(manifests) => {
            writeln!(out, "{} manifests ok", manifests.len())?;
            Ok(true)
        }
        Err(findings) => {
            print_findings(repo_root, &findings, out)?;
            Ok(false)
        }
    }
}

fn gen_providers(
    repo_root: &Path,
    check: bool,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<bool> {
    let result = if check {
        check_fresh(repo_root)
    } else {
        write(repo_root)
    };
    match result {
        Ok(()) => Ok(true),
        Err(GenerateError::Invalid(findings)) => {
            print_findings(repo_root, &findings, out)?;
            Ok(false)
        }
        Err(error) => {
            writeln!(err, "{error}")?;
            Ok(false)
        }
    }
}

fn print_findings(repo_root: &Path, findings: &[Finding], out: &mut impl Write) -> io::Result<()> {
    for finding in findings {
        let file = finding
            .file
            .strip_prefix(repo_root)
            .unwrap_or(&finding.file);
        writeln!(out, "{}: {}", file.display(), finding.message)?;
    }
    Ok(())
}
