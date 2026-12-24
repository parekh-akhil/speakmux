//! Questions a command asks. Without a terminal nobody can answer, so a
//! command names the flag that answers and ends; it never waits.

use std::io::{self, IsTerminal as _, Read as _, Write as _};

/// Whether somebody can answer: standard input and standard error, where the
/// questions go, are a terminal.
pub fn can_ask() -> bool {
    io::stdin().is_terminal() && io::stderr().is_terminal()
}

/// The answer to `question`, without the spaces around it.
///
/// # Errors
///
/// One sentence that names `flag` when nobody can answer, or that the answer
/// could not be read.
pub fn line(question: &str, flag: &str) -> Result<String, String> {
    if !can_ask() {
        return Err(format!("add {flag}: there is no terminal to ask in"));
    }
    show(&format!("{question} "));
    let mut answer = String::new();
    match io::stdin().read_line(&mut answer) {
        Ok(0) => Err("no answer, so nothing was done".to_owned()),
        Ok(_) => Ok(answer.trim().to_owned()),
        Err(error) => Err(format!("the answer could not be read: {error}")),
    }
}

/// Whether the answer to `question` is yes; pressing Enter means `usual`.
///
/// # Errors
///
/// As [`line()`].
pub fn yes(question: &str, usual: bool, flag: &str) -> Result<bool, String> {
    let choice = if usual { "[Y/n]" } else { "[y/N]" };
    loop {
        let answer = line(&format!("{question} {choice}"), flag)?;
        match answer.to_ascii_lowercase().as_str() {
            "" => return Ok(usual),
            "y" | "yes" => return Ok(true),
            "n" | "no" => return Ok(false),
            _ => show("Please answer y or n.\n"),
        }
    }
}

/// The place of the one of `choices` that is chosen by its number.
///
/// # Errors
///
/// As [`line()`].
pub fn choose(question: &str, choices: &[String], flag: &str) -> Result<usize, String> {
    if can_ask() {
        let mut text = format!("{question}\n");
        for (place, choice) in choices.iter().enumerate() {
            text.push_str(&format!("  {:>2}  {choice}\n", place + 1));
        }
        show(&text);
    }
    loop {
        let answer = line("Number:", flag)?;
        match answer.parse::<usize>() {
            Ok(number) if (1..=choices.len()).contains(&number) => return Ok(number - 1),
            _ => show(&format!(
                "Please give a number from 1 to {}.\n",
                choices.len()
            )),
        }
    }
}

/// The answer to `question`, which is not shown while it is typed.
///
/// # Errors
///
/// As [`line()`].
pub fn hidden(question: &str, flag: &str) -> Result<String, String> {
    if !can_ask() {
        return Err(format!("add {flag}: there is no terminal to ask in"));
    }
    rpassword::prompt_password(format!("{question} "))
        .map(|answer| answer.trim().to_owned())
        .map_err(|error| format!("the answer could not be read: {error}"))
}

/// The most of standard input that is read for a key, in bytes: more than
/// any key has.
const MOST: u64 = 16 * 1024;

/// The first line of standard input, without the spaces around it.
///
/// # Errors
///
/// The one problem that it could not be read, or is empty.
pub fn piped() -> Result<String, String> {
    let mut text = String::new();
    io::stdin()
        .lock()
        .take(MOST)
        .read_to_string(&mut text)
        .map_err(|error| format!("standard input could not be read: {error}"))?;
    match text.lines().next().map(str::trim) {
        Some(line) if !line.is_empty() => Ok(line.to_owned()),
        _ => Err("standard input is empty".to_owned()),
    }
}

/// Shows `text` where the questions go, away from the output of a command.
pub fn show(text: &str) {
    let mut out = io::stderr().lock();
    // Nothing more can be done when standard error is closed.
    let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
}
