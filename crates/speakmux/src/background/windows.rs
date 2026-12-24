//! A hidden process of the signed-in user on Windows, and its entry in the
//! list of programs that start at sign-in. Neither needs an administrator.

#[cfg(windows)]
pub use on_windows::{at_sign_in, set_at_sign_in, start};

#[cfg(not(windows))]
pub use elsewhere::{at_sign_in, set_at_sign_in, start};

/// The program without a console that starts the gateway at sign-in. The
/// program `speakmux` itself would flash a window.
#[cfg_attr(not(windows), allow(dead_code))]
const WINDOWLESS: &str = "speakmuxw.exe";

/// The longest command line that Windows takes from the list.
#[cfg_attr(not(windows), allow(dead_code))]
const LONGEST: usize = 260;

/// `words` as one command line, which the program splits into the same words
/// again: by the rules of the C runtime, which Rust programs follow.
#[cfg_attr(not(windows), allow(dead_code))]
fn command_line<'a>(words: impl IntoIterator<Item = &'a str>) -> String {
    let mut line = String::new();
    for word in words {
        if !line.is_empty() {
            line.push(' ');
        }
        line.push('"');
        let mut slashes = 0;
        for character in word.chars() {
            match character {
                '\\' => slashes += 1,
                // The slashes before a quotation mark, and the mark, are
                // each escaped with a slash.
                '"' => {
                    line.extend(std::iter::repeat_n('\\', slashes + 1));
                    slashes = 0;
                }
                _ => slashes = 0,
            }
            line.push(character);
        }
        line.extend(std::iter::repeat_n('\\', slashes));
        line.push('"');
    }
    line
}

#[cfg(windows)]
mod on_windows {
    use winsafe::{CreateProcess, HKEY, RegistryValue, STARTUPINFO, SysResult, co};

    use super::{LONGEST, WINDOWLESS, command_line};
    use crate::background::{AtSignIn, Service};

    /// The user's own list of programs that start at sign-in.
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    /// Starts `service` with no window, and in a process group of its own,
    /// so that Ctrl+C in this terminal does not reach it.
    ///
    /// It is given none of the handles of this process. With the standard
    /// library it would get them all, and a script that reads what
    /// `speakmux start` prints would wait until the gateway ends.
    pub fn start(service: &Service) -> Result<(), String> {
        let program = service.program.display().to_string();
        let arguments = service.arguments();
        let words = std::iter::once(program.as_str()).chain(arguments.iter().map(String::as_str));
        let line = command_line(words);
        let folder = service.folder().display().to_string();
        let flags = co::CREATE::NO_WINDOW | co::CREATE::NEW_PROCESS_GROUP;
        let start = |flags| {
            CreateProcess(
                Some(&program),
                Some(&line),
                None,
                None,
                false,
                flags,
                &[],
                Some(&folder),
                &mut STARTUPINFO::default(),
            )
            .map(drop)
        };
        // Some terminals end every process that they started, in a job, when
        // they are closed. Leaving the job is refused by a few.
        start(flags | co::CREATE::BREAKAWAY_FROM_JOB)
            .or_else(|_| start(flags))
            .map_err(|error| format!("{program}: could not be started: {error}"))?;
        // The entry names the program that was used last. One that cannot be
        // written keeps the old one, and the gateway runs all the same.
        if at_sign_in(service) == AtSignIn::On {
            let _ = set_at_sign_in(service, true);
        }
        Ok(())
    }

    pub fn at_sign_in(service: &Service) -> AtSignIn {
        let entry =
            HKEY::CURRENT_USER.RegGetValue(Some(RUN), Some(&service.name), co::RRF::RT_REG_SZ);
        match entry {
            Ok(_) => AtSignIn::On,
            Err(_) => AtSignIn::Off,
        }
    }

    pub fn set_at_sign_in(service: &Service, on: bool) -> Result<(), String> {
        let failed =
            |error| format!("the list of programs at sign-in could not be changed: {error}");
        if !on {
            if at_sign_in(service) == AtSignIn::Off {
                return Ok(());
            }
            return change(|key| key.RegDeleteValue(Some(&service.name))).map_err(failed);
        }
        let windowless = service.program.with_file_name(WINDOWLESS);
        if !windowless.is_file() {
            return Err(format!(
                "{} is missing, which starts speakmux with no window. From a copy of the \
                 repository, `cargo install --path crates/speakmux --locked` installs both \
                 programs.",
                windowless.display()
            ));
        }
        let program = windowless.display().to_string();
        let config = service.config.display().to_string();
        let line = command_line([program.as_str(), "--config", config.as_str()]);
        if line.encode_utf16().count() > LONGEST {
            return Err(format!(
                "Windows takes at most {LONGEST} characters for a program at sign-in, and this \
                 one needs more: move speakmux or its settings to a folder with a shorter path"
            ));
        }
        change(|key| key.RegSetValueEx(Some(&service.name), RegistryValue::Sz(line)))
            .map_err(failed)
    }

    /// Opens the list to change it. A user without one gets one.
    fn change(change: impl FnOnce(&HKEY) -> SysResult<()>) -> SysResult<()> {
        let (key, _) = HKEY::CURRENT_USER.RegCreateKeyEx(
            RUN,
            None,
            co::REG_OPTION::NON_VOLATILE,
            co::KEY::SET_VALUE,
            None,
        )?;
        change(&key)
    }
}

/// Never called: [`super::Manager`] asks for these on Windows only.
#[cfg(not(windows))]
mod elsewhere {
    use crate::background::{AtSignIn, Service};

    const NOT_HERE: &str = "this is only for Windows";

    pub fn start(_service: &Service) -> Result<(), String> {
        Err(NOT_HERE.to_owned())
    }

    pub fn at_sign_in(_service: &Service) -> AtSignIn {
        AtSignIn::NotOffered
    }

    pub fn set_at_sign_in(_service: &Service, _on: bool) -> Result<(), String> {
        Err(NOT_HERE.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_line_is_split_into_the_same_words() {
        assert_eq!(
            command_line([r"C:\a b\speakmux.exe", "serve", "--config", r"D:\x\"]),
            r#""C:\a b\speakmux.exe" "serve" "--config" "D:\x\\""#
        );
        assert_eq!(command_line([r#"a"b"#, r#"a\"b"#]), r#""a\"b" "a\\\"b""#);
    }
}
