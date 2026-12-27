//! The `cargo xtask` command line: its arguments and the commands they run.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::check::{Finding, check, load_valid};
use crate::generate::{GenerateError, check_fresh, write};
use crate::testlist::{TestList, TestListError};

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
#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum Command {
    /// Check every provider manifest and the evidence behind its capabilities.
    CheckManifests,
    /// Generate PROVIDERS.md from the provider manifests.
    GenProviders {
        /// Fail instead of writing when PROVIDERS.md is not up to date.
        #[arg(long)]
        check: bool,
    },
    /// Build the web page into web/dist, for the gateway to embed (needs Node.js and npm).
    Web,
    /// Fetch the speech library for this computer and check it, for `--features local-speech`.
    LocalEngine,
    /// Write the licence texts of everything a release ships to a file. Build the web page first.
    Licences {
        /// The file to write.
        #[arg(long, value_name = "PATH")]
        out: PathBuf,
        /// The features of the release, such as `local-speech`.
        #[arg(long, value_delimiter = ',')]
        features: Vec<String>,
    },
    /// Write web/src/api/openapi.json, the description of the admin API.
    GenApi {
        /// Fail instead of writing when the file is not up to date.
        #[arg(long)]
        check: bool,
    },
}

/// The repository this xtask was built from: the parent of the `xtask` crate.
#[must_use]
pub fn default_repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Runs `command` against the repository at `repo_root`, asking Cargo for the
/// compiled test list when `check-manifests` needs it.
///
/// See [`run_with`] for the reports and the exit code.
pub fn run(
    repo_root: &Path,
    command: Command,
    out: &mut impl Write,
    err: &mut impl Write,
) -> ExitCode {
    run_with(repo_root, command, out, err, TestList::from_cargo)
}

/// Runs `command` against the repository at `repo_root`, reading the compiled
/// test list with `load_tests`.
///
/// `load_tests` is called only by `check-manifests`, and only when the provider
/// manifests are valid and there is at least one of them. When it fails, the
/// failure is reported as one finding on `Cargo.toml` and no capability is
/// reported as missing.
///
/// Reports go to `out` (`N manifests ok`, or one `path: message` line per
/// finding, with the path relative to `repo_root`), and other errors go to
/// `err`. Returns [`ExitCode::SUCCESS`] when the command passes, and
/// [`ExitCode::FAILURE`] when it finds a problem, cannot read or write a file,
/// or cannot write its report.
pub fn run_with<F>(
    repo_root: &Path,
    command: Command,
    out: &mut impl Write,
    err: &mut impl Write,
    load_tests: F,
) -> ExitCode
where
    F: FnOnce(&Path) -> Result<TestList, TestListError>,
{
    let result = match command {
        Command::CheckManifests => check_manifests(repo_root, out, load_tests),
        Command::GenProviders { check } => gen_providers(repo_root, check, out, err),
        Command::GenApi { check } => gen_api(repo_root, check, err),
        Command::Licences { out: to, features } => {
            crate::licences::write(repo_root, &features, &to, out)
                .map(|()| true)
                .or_else(|error| {
                    writeln!(err, "{error}")?;
                    Ok(false)
                })
        }
        Command::LocalEngine => crate::local_engine::fetch(repo_root, out)
            .map(|()| true)
            .or_else(|error| {
                writeln!(err, "{error}")?;
                Ok(false)
            }),
        Command::Web => crate::web::build(repo_root, out, err).or_else(|error| {
            writeln!(err, "npm could not be started: {error}")?;
            Ok(false)
        }),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) | Err(_) => ExitCode::FAILURE,
    }
}

fn check_manifests<F>(repo_root: &Path, out: &mut impl Write, load_tests: F) -> io::Result<bool>
where
    F: FnOnce(&Path) -> Result<TestList, TestListError>,
{
    let manifests = match load_valid(repo_root) {
        Ok(manifests) => manifests,
        Err(findings) => {
            print_findings(repo_root, &findings, out)?;
            return Ok(false);
        }
    };
    if manifests.is_empty() {
        writeln!(out, "0 manifests ok")?;
        return Ok(true);
    }
    let tests = match load_tests(repo_root) {
        Ok(tests) => tests,
        Err(error) => {
            let finding = Finding {
                file: repo_root.join("Cargo.toml"),
                message: format!("test list cannot be read: {error}"),
            };
            print_findings(repo_root, &[finding], out)?;
            return Ok(false);
        }
    };
    let findings = check(repo_root, &tests);
    if findings.is_empty() {
        writeln!(out, "{} manifests ok", manifests.len())?;
        Ok(true)
    } else {
        print_findings(repo_root, &findings, out)?;
        Ok(false)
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

fn gen_api(repo_root: &Path, check: bool, err: &mut impl Write) -> io::Result<bool> {
    let result = if check {
        crate::gen_api::check_fresh(repo_root)
    } else {
        crate::gen_api::write(repo_root)
    };
    match result {
        Ok(()) => Ok(true),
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
