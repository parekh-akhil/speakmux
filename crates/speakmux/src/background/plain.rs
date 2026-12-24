//! A process of its own, for a Linux without a systemd user session, such as
//! some containers and WSL, and for any other Unix.

use std::process::{Command, Stdio};

use super::Service;

/// Starts `service` in a process group of its own, so that Ctrl+C in this
/// terminal does not reach it. The gateway itself ignores the closing of the
/// terminal (`SIGHUP`).
pub fn start(service: &Service) -> Result<(), String> {
    let mut command = Command::new(&service.program);
    command
        .args(service.arguments())
        .current_dir(service.folder())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command.spawn().map(drop).map_err(|error| {
        format!(
            "{}: could not be started: {error}",
            service.program.display()
        )
    })
}
