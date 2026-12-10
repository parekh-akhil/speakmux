//! The `cargo xtask` command line.

use std::path::Path;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use xtask::check::load_valid;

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
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    match cli.command {
        Command::CheckManifests => check_manifests(&root),
    }
}

fn check_manifests(root: &Path) -> ExitCode {
    match load_valid(root) {
        Ok(manifests) => {
            println!("{} manifests ok", manifests.len());
            ExitCode::SUCCESS
        }
        Err(findings) => {
            for finding in &findings {
                let file = finding.file.strip_prefix(root).unwrap_or(&finding.file);
                println!("{}: {}", file.display(), finding.message);
            }
            ExitCode::FAILURE
        }
    }
}
