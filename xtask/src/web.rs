//! `cargo xtask web`: builds the web page into `web/dist`, where the gateway
//! embeds it when it is built with the feature `web-ui`.

use std::io::{self, Write};
use std::path::Path;
use std::process::Command;

/// The program that runs npm on this system.
const NPM: &str = if cfg!(windows) { "npm.cmd" } else { "npm" };

/// Installs the web app's dependencies from its lock file and builds it.
///
/// # Errors
///
/// Returns an error when npm cannot be started; a step that fails is
/// reported on `err` and gives `Ok(false)`.
pub fn build(repo_root: &Path, out: &mut impl Write, err: &mut impl Write) -> io::Result<bool> {
    let web = repo_root.join("web");
    for args in [&["ci"][..], &["run", "build"][..]] {
        writeln!(out, "npm {} (in web/)", args.join(" "))?;
        let status = Command::new(NPM).args(args).current_dir(&web).status()?;
        if !status.success() {
            writeln!(err, "npm {} failed: {status}", args.join(" "))?;
            return Ok(false);
        }
    }
    writeln!(out, "built web/dist; build the gateway again to embed it")?;
    Ok(true)
}
