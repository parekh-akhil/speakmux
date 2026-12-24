//! `speakmux web`: opens the web page of the running gateway.

use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

use speakmux_server::admin::SETUP_LINK;

use crate::gateway::Gateway;
use crate::outcome::{run as run_command, say};

/// Opens the web page of the gateway that runs with the settings file
/// `config` in the browser, or with `print` only prints its address.
///
/// While no admin password is set, it prints a new setup link and opens
/// nothing: the link holds a code, and other users of the computer can read
/// what a program is started with.
pub fn run(config: &Path, print: bool) -> ExitCode {
    run_command(async {
        let gateway = Gateway::running(config).await?;
        if let Some(link) = setup_link(&gateway).await? {
            say(&link);
            return Ok(ExitCode::SUCCESS);
        }
        let url = format!("{}/", gateway.url());
        if print {
            say(&url);
        } else if open(&url) {
            say(&format!("Opened {url} in your browser."));
        } else {
            say(&format!(
                "No browser could be opened. The web page is at {url}"
            ));
        }
        Ok(ExitCode::SUCCESS)
    })
}

/// What to tell the user of `gateway` while no admin password is set: a new
/// link to choose one, which ends any older one.
pub async fn setup_link(gateway: &Gateway) -> Result<Option<String>, String> {
    let answer = gateway.post(SETUP_LINK, None).await?;
    Ok(answer["link"].as_str().map(|link| {
        format!(
            "No admin password is set yet. To choose one, open this link in a browser on this \
             computer; it works once, within an hour:\n\n    {link}\n"
        )
    }))
}

/// Asks the system to open `url` in the user's browser; whether it took it.
fn open(url: &str) -> bool {
    let (program, before): (&str, &[&str]) = if cfg!(windows) {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else if cfg!(target_os = "macos") {
        ("open", &[])
    } else {
        ("xdg-open", &[])
    };
    Command::new(program)
        .args(before)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}
