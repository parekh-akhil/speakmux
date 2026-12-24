//! The `speakmux` command line.

mod admin;
mod check_config;
mod gateway;
mod help;
mod home;
mod outcome;
mod report;
mod running;
mod serve;
mod status;
mod stop;
mod store;
mod web;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};

/// Self-hosted gateway for speech-to-text and text-to-speech providers.
#[derive(Parser)]
#[command(
    name = "speakmux",
    version,
    subcommand_required = true,
    arg_required_else_help = true,
    after_help = "Examples:\n  \
        speakmux serve            Run the gateway in this terminal\n  \
        speakmux status           See whether it runs, and where\n  \
        speakmux web              Open its web page\n  \
        speakmux help status      Read about one command"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

/// Which settings file a command reads.
#[derive(Args)]
struct Settings {
    /// The configuration file. A relative path starts at the current
    /// directory [default: config.toml in the folder SPEAKMUX_HOME names,
    /// or in .speakmux in your home folder]
    #[arg(long, value_name = "PATH")]
    config: Option<PathBuf>,
}

impl Settings {
    /// Runs `command` with the settings file.
    fn read(self, command: impl FnOnce(&Path) -> ExitCode) -> ExitCode {
        match home::settings(self.config) {
            Ok(path) => command(&path),
            Err(problem) => outcome::failed(&problem),
        }
    }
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
    #[command(after_help = "Examples:\n  \
        speakmux check-config\n  \
        speakmux check-config --config config.toml")]
    CheckConfig {
        #[command(flatten)]
        settings: Settings,
    },
    /// Run the gateway in this terminal, until Ctrl+C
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
    /// code 0. A second Ctrl+C stops it at once, with exit code 130. The
    /// signal SIGTERM and `speakmux stop` stop it in the same order.
    ///
    /// While it runs, the files `config.toml.lock` and
    /// `config.toml.run.json` stand next to the configuration file: `status`,
    /// `stop` and `web` find the gateway by them. A second gateway with the
    /// same file is refused.
    #[command(after_help = "Examples:\n  \
        speakmux serve\n  \
        speakmux serve --config config.toml")]
    Serve {
        #[command(flatten)]
        settings: Settings,
    },
    /// Say whether the gateway runs, where, and whether anything is wrong
    ///
    /// Prints its address, how long it has run, its providers and routes,
    /// and then anything that waits for you: a problem in the configuration
    /// file, a change made by hand and not loaded yet, a key without a
    /// value. It calls no provider.
    ///
    /// The exit code is 0 while it runs, 3 when it does not, and 1 when that
    /// could not be found out.
    #[command(after_help = "Examples:\n  \
        speakmux status\n  \
        speakmux status --json")]
    Status {
        #[command(flatten)]
        settings: Settings,
        /// Print JSON, for a script
        #[arg(long)]
        json: bool,
    },
    /// Stop the gateway
    ///
    /// It takes no new connection, finishes the requests in progress within
    /// `shutdown_grace_ms` of `[server]` and ends; the command waits until
    /// it has. It stops a gateway started in another terminal too. When none
    /// runs it says so, and the exit code is 0.
    #[command(after_help = "Examples:\n  \
        speakmux stop\n  \
        speakmux stop --force")]
    Stop {
        #[command(flatten)]
        settings: Settings,
        /// End it at once and cut off the requests in progress
        #[arg(long)]
        force: bool,
    },
    /// Open the web page of the running gateway
    ///
    /// The page has the playgrounds, the providers, the routes, the keys for
    /// your apps and what you have used. While no admin password is set, the
    /// command prints a link to choose one; a link printed before then stops
    /// working.
    #[command(after_help = "Examples:\n  \
        speakmux web\n  \
        speakmux web --print      Only print the address")]
    Web {
        #[command(flatten)]
        settings: Settings,
        /// Print the address and open nothing
        #[arg(long)]
        print: bool,
    },
    /// Manage the admin of the web page
    #[command(after_help = "Example:\n  \
        speakmux admin help reset-password")]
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
    #[command(after_help = "Examples:\n  \
        speakmux admin reset-password\n  \
        speakmux admin reset-password --config config.toml")]
    ResetPassword {
        #[command(flatten)]
        settings: Settings,
    },
}

fn main() -> ExitCode {
    let cli: Cli = match help::read(std::env::args_os().collect()) {
        Ok(cli) => cli,
        Err(code) => return code,
    };
    match cli.command {
        Command::CheckConfig { settings } => settings.read(check_config::run),
        Command::Serve { settings } => settings.read(serve::run),
        Command::Status { settings, json } => settings.read(|path| status::run(path, json)),
        Command::Stop { settings, force } => settings.read(|path| stop::run(path, force)),
        Command::Web { settings, print } => settings.read(|path| web::run(path, print)),
        Command::Admin(AdminCommand::ResetPassword { settings }) => {
            settings.read(admin::reset_password)
        }
    }
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;
