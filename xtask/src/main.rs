//! The `cargo xtask` command line.

use std::io;
use std::process::ExitCode;

use clap::Parser;
use xtask::cli::{Cli, default_repo_root, run};

fn main() -> ExitCode {
    let cli = Cli::parse();
    let repo_root = cli.repo_root.unwrap_or_else(default_repo_root);
    run(
        &repo_root,
        cli.command,
        &mut io::stdout().lock(),
        &mut io::stderr().lock(),
    )
}
