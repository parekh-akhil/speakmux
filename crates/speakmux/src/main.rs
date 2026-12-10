//! The `speakmux` command line.

use clap::Parser;

/// Self-hosted gateway for speech-to-text and text-to-speech providers.
#[derive(Parser)]
#[command(name = "speakmux", version)]
struct Cli {}

fn main() {
    Cli::parse();
}
