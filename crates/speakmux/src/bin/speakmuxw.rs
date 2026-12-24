//! `speakmuxw`: starts the gateway at sign-in on Windows, with no window.
//!
//! Windows opens a console window for a program that has a console, as
//! `speakmux` does. This one has none, and does one thing: it runs `speakmux
//! start`, from the same folder and with the words it was given itself, with
//! no window either. On other systems it does nothing.

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::process::ExitCode;

#[cfg(windows)]
fn main() -> ExitCode {
    use std::os::windows::process::CommandExt as _;

    /// `CREATE_NO_WINDOW` of the Windows API.
    const NO_WINDOW: u32 = 0x0800_0000;

    let Ok(program) = std::env::current_exe() else {
        return ExitCode::FAILURE;
    };
    let started = std::process::Command::new(program.with_file_name("speakmux.exe"))
        .arg("start")
        .args(std::env::args_os().skip(1))
        .creation_flags(NO_WINDOW)
        .status();
    match started {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("speakmuxw is only for Windows; use `speakmux start`");
    ExitCode::FAILURE
}
