//! The `cargo xtask` command line.

use clap::Parser;

/// Repository maintenance commands for speakmux.
#[derive(Parser)]
#[command(name = "xtask")]
struct Cli {}

fn main() {
    Cli::parse();
}
