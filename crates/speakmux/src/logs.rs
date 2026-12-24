//! `speakmux logs`: what the gateway in the background has logged.

use std::fs::File;
use std::io::{self, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use crate::log;
use crate::outcome::failed;

/// How often a followed log is looked at.
const LOOK_EVERY: Duration = Duration::from_millis(300);

/// How much of a file is read at once, from its end.
const PIECE: u64 = 64 * 1024;

/// Prints the last `lines` lines of the logs of the settings file `config`,
/// and with `follow` everything that comes after, until Ctrl+C.
pub fn run(config: &Path, lines: usize, follow: bool) -> ExitCode {
    let shown = |error: &io::Error| {
        let folder = log::folder(config);
        failed(&format!("{}: {error}", folder.display()))
    };
    let files = match log::files(config) {
        Ok(files) => files,
        Err(error) => return shown(&error),
    };
    if files.is_empty() && !follow {
        return failed(
            "There is no log yet. `speakmux start` begins one; `speakmux serve` logs in its own \
             terminal.",
        );
    }
    let printed = last(&files, lines).and_then(|(text, read)| {
        print(&text)?;
        if follow {
            following(config, read)?;
        }
        Ok(())
    });
    match printed {
        Ok(()) => ExitCode::SUCCESS,
        // The reader has seen enough, as `head` does.
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => shown(&error),
    }
}

/// How far a log has been read: its newest file, up to a place in it.
type Read = Option<(PathBuf, u64)>;

/// The last `lines` lines of `files`, which begin with the oldest.
fn last(files: &[PathBuf], lines: usize) -> io::Result<(Vec<u8>, Read)> {
    let mut text = Vec::new();
    let mut missing = lines;
    let mut read = None;
    for path in files.iter().rev() {
        if missing == 0 && read.is_some() {
            break;
        }
        let (mut end, length) = end_of(path, missing)?;
        missing -= count(&end).min(missing);
        read.get_or_insert_with(|| (path.clone(), length));
        end.append(&mut text);
        text = end;
    }
    Ok((text, read))
}

/// The last `lines` lines of the file at `path`, and its length.
fn end_of(path: &Path, lines: usize) -> io::Result<(Vec<u8>, u64)> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    let mut start = length;
    let mut text = Vec::new();
    // One line end more than `lines` shows where the first of them begins.
    while start > 0 && count(&text) <= lines {
        let piece = start.min(PIECE);
        start -= piece;
        file.seek(SeekFrom::Start(start))?;
        let mut before = Vec::new();
        (&mut file).take(piece).read_to_end(&mut before)?;
        before.append(&mut text);
        text = before;
    }
    let skipped = count(&text).saturating_sub(lines);
    let ends = text.iter().enumerate().filter(|(_, byte)| **byte == b'\n');
    let from = match skipped {
        0 => 0,
        _ => ends.map(|(at, _)| at + 1).nth(skipped - 1).unwrap_or(0),
    };
    Ok((text.split_off(from), length))
}

/// How many lines end in `text`.
fn count(text: &[u8]) -> usize {
    text.iter().filter(|byte| **byte == b'\n').count()
}

/// Prints what is added to the logs of `config` after what has been `read`.
/// Ends only with the process or with an error.
fn following(config: &Path, mut read: Read) -> io::Result<()> {
    loop {
        for path in log::files(config)? {
            let from = match &read {
                Some((last, _)) if path < *last => continue,
                Some((last, length)) if path == *last => *length,
                _ => 0,
            };
            let mut file = match File::open(&path) {
                // The oldest is removed when a new one begins.
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                file => file?,
            };
            file.seek(SeekFrom::Start(from))?;
            let mut text = Vec::new();
            let more = file.read_to_end(&mut text)?;
            print(&text)?;
            read = Some((path, from + more as u64));
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

fn print(text: &[u8]) -> io::Result<()> {
    if text.is_empty() {
        return Ok(());
    }
    let mut out = io::stdout().lock();
    out.write_all(text)?;
    out.flush()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_last_lines_are_found_across_files_and_pieces() {
        let folder = tempfile::tempdir().unwrap();
        let old = folder.path().join("a");
        let new = folder.path().join("b");
        std::fs::write(&old, "one\ntwo\n").unwrap();
        std::fs::write(&new, "three\nfour\n").unwrap();
        let files = [old, new.clone()];
        let text = |lines| String::from_utf8(last(&files, lines).unwrap().0).unwrap();
        assert_eq!(text(0), "");
        assert_eq!(text(1), "four\n");
        assert_eq!(text(3), "two\nthree\nfour\n");
        assert_eq!(text(9), "one\ntwo\nthree\nfour\n");
        assert_eq!(last(&files, 0).unwrap().1, Some((new.clone(), 11)));

        let long = "x".repeat(usize::try_from(PIECE).unwrap() - 3);
        std::fs::write(&new, format!("{long}\n{long}\nlast\n")).unwrap();
        assert_eq!(text(2), format!("{long}\nlast\n"));
        assert_eq!(last(&[], 5).unwrap(), (Vec::new(), None));
    }
}
