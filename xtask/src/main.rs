//! The `cargo xtask` command line.

use std::path::Path;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use xtask::check::{Finding, load_valid};
use xtask::generate::{GenerateError, check_fresh, write};

/// Repository maintenance commands for speakmux.
#[derive(Parser)]
#[command(name = "xtask")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check every provider manifest and its tests against the repository rules.
    CheckManifests,
    /// Generate PROVIDERS.md from the provider manifests.
    GenProviders {
        /// Fail instead of writing when PROVIDERS.md is not up to date.
        #[arg(long)]
        check: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    match cli.command {
        Command::CheckManifests => check_manifests(&root),
        Command::GenProviders { check } => gen_providers(&root, check),
    }
}

fn check_manifests(root: &Path) -> ExitCode {
    match load_valid(root) {
        Ok(manifests) => {
            println!("{} manifests ok", manifests.len());
            ExitCode::SUCCESS
        }
        Err(findings) => {
            print_findings(root, &findings);
            ExitCode::FAILURE
        }
    }
}

fn gen_providers(root: &Path, check: bool) -> ExitCode {
    let result = if check {
        check_fresh(root)
    } else {
        write(root)
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(GenerateError::Invalid(findings)) => {
            print_findings(root, &findings);
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn print_findings(root: &Path, findings: &[Finding]) {
    for finding in findings {
        let file = finding.file.strip_prefix(root).unwrap_or(&finding.file);
        println!("{}: {}", file.display(), finding.message);
    }
}
