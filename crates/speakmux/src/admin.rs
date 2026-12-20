//! `speakmux admin reset-password`: sets a new admin password for the web
//! page, read from standard input, and signs out every session.

use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::ExitCode;

use speakmux_core::config::load;
use speakmux_server::admin::password::{hash, weakness};

use crate::check_config::read;
use crate::store;

/// Reads the new password from the first line of standard input and stores
/// its hash in the store of the configuration at `path`. Problems go to
/// standard error, one per line, with exit code 1.
pub fn reset_password(path: &Path) -> ExitCode {
    let shown = path.display().to_string();
    match reset(path, &shown, &mut io::stdin().lock()) {
        Ok(()) => {
            // Nothing more can be done when standard output is closed.
            let _ = writeln!(
                io::stdout().lock(),
                "The admin password is set, and every session is signed out."
            );
            ExitCode::SUCCESS
        }
        Err(problems) => {
            let lines: String = problems.iter().map(|line| format!("{line}\n")).collect();
            let _ = io::stderr().lock().write_all(lines.as_bytes());
            ExitCode::FAILURE
        }
    }
}

/// [`reset_password`], with the password read from `input`.
fn reset(path: &Path, shown: &str, input: &mut impl BufRead) -> Result<(), Vec<String>> {
    let text = read(path, shown)?;
    let config = load(&text, shown).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| error.to_string())
            .collect::<Vec<_>>()
    })?;
    let mut line = String::new();
    input
        .read_line(&mut line)
        .map_err(|error| vec![format!("the password could not be read: {error}")])?;
    let password = line.trim_end_matches(['\n', '\r']);
    if let Some(rule) = weakness(password) {
        return Err(vec![rule.to_owned()]);
    }
    let hash = hash(password).ok_or_else(|| {
        vec!["the system gave no random bytes for the password's salt".to_owned()]
    })?;
    let store = store::open(&config, path, shown).map_err(|problem| vec![problem])?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    store
        .set_password(&hash, now)
        .map_err(|error| vec![format!("{shown}: {error}")])
}
