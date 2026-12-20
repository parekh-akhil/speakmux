//! The `speakmux` command line.

mod admin;
mod check_config;
mod report;
mod serve;
mod store;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// Self-hosted gateway for speech-to-text and text-to-speech providers.
#[derive(Parser)]
#[command(
    name = "speakmux",
    version,
    subcommand_required = true,
    arg_required_else_help = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check a configuration file and print what it will do
    ///
    /// When the file is valid, the provider entries, the chains and, for
    /// every chain, the effective value of every routing switch are printed
    /// to standard output, then the gateway's own settings, and the exit
    /// code is 0. A value that differs from its default is marked "(default
    /// N)", and one that the chain's own table sets is marked "set on this
    /// chain". A chain that names a model the provider's manifest does not
    /// list gets a line that starts with "Warning:"; the exit code stays 0.
    ///
    /// Otherwise every problem is printed to standard error, one per line,
    /// as `file:line:column: message`, and the exit code is 1. A file that
    /// does not exist, is a directory or cannot be read is such a problem.
    ///
    /// No secret is resolved or printed. For every credential and gateway
    /// key written `env:NAME` the report says whether the environment
    /// variable NAME is set here. A credential or a gateway key whose
    /// variable is not set is reported and is not an error, because the
    /// check may run on another machine than the gateway; the last line
    /// says that `serve` will refuse to start while such variables are not
    /// set. While authentication is on, a file that lists no gateway key is
    /// not an error: the report notes that apps are served only with access
    /// keys made on the web page.
    CheckConfig {
        /// The configuration file. A relative path starts at the current
        /// directory
        #[arg(long, value_name = "PATH", default_value = check_config::DEFAULT_PATH)]
        config: PathBuf,
    },
    /// Run the gateway until Ctrl+C
    ///
    /// Reads the configuration file and refuses to start on any problem
    /// that `check-config` reports or that would stop the gateway from
    /// serving (a gateway key or a credential whose environment variable is
    /// not set, for example). Then it binds the address `listen` of
    /// `[server]`, asks the providers for their voices, builds every chain
    /// and begins to answer. Problems are printed to standard error, one
    /// per line, as `file:line:column: message`, and the exit code is 1.
    ///
    /// One line per request is logged to standard error. On Ctrl+C no new
    /// connection is taken; requests in progress are answered within
    /// `shutdown_grace_ms` of `[server]`, then the gateway stops with exit
    /// code 0. A second Ctrl+C stops it at once, with exit code 130.
    Serve {
        /// The configuration file. A relative path starts at the current
        /// directory
        #[arg(long, value_name = "PATH", default_value = check_config::DEFAULT_PATH)]
        config: PathBuf,
    },
    /// Manage the admin of the web page
    #[command(subcommand)]
    Admin(AdminCommand),
}

#[derive(Subcommand)]
enum AdminCommand {
    /// Set a new admin password, read from standard input
    ///
    /// The first line of standard input is the new password: 12 to 256
    /// characters, not one that people try first. Its hash is stored in
    /// the store of the configuration file (`[store] path`), and every
    /// session of the web page is signed out. Use it when the password is
    /// lost; a running gateway takes the new one at the next sign-in.
    ResetPassword {
        /// The configuration file. A relative path starts at the current
        /// directory
        #[arg(long, value_name = "PATH", default_value = check_config::DEFAULT_PATH)]
        config: PathBuf,
    },
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::CheckConfig { config } => check_config::run(&config),
        Command::Serve { config } => serve::run(&config),
        Command::Admin(AdminCommand::ResetPassword { config }) => admin::reset_password(&config),
    }
}
