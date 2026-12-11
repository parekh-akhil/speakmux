//! The list of compiled tests in `speakmux-providers`, which is the evidence
//! for a manifest's test-backed capabilities.

use std::collections::BTreeSet;
use std::env;
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::Command;

const PROVIDERS_PACKAGE: &str = "speakmux-providers";
const LIVE_PREFIX: &str = "live_";
const MAX_STDERR_CHARS: usize = 2000;

/// Why the compiled test list could not be read.
#[derive(Debug, thiserror::Error)]
pub enum TestListError {
    /// Cargo could not be started.
    #[error("cannot start {program}: {source}")]
    Start {
        /// The command that was run.
        program: String,
        /// The underlying I/O error.
        source: io::Error,
    },
    /// Cargo ran and exited with a failure, for example when the providers
    /// crate does not compile or the repository has no `Cargo.toml`.
    #[error("{program} exited with {status}: {stderr}")]
    Failed {
        /// The command that was run.
        program: String,
        /// How the command ended.
        status: String,
        /// What the command wrote to standard error, trimmed.
        stderr: String,
    },
    /// Cargo succeeded but its test list is not valid UTF-8 text.
    #[error("{program} printed a test list that is not valid UTF-8 (standard error: {stderr})")]
    Unreadable {
        /// The command that was run.
        program: String,
        /// What the command wrote to standard error, trimmed.
        stderr: String,
    },
}

/// The tests compiled into `speakmux-providers`, as `(provider, test)` pairs.
///
/// A test name has the shape `<provider>::<module path>::<test>`. The provider
/// is the first segment and the test is the last, so
/// `groq::tests::cap_stt_sync` and `groq::live::live_stt_sync` both belong to
/// `groq`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TestList {
    tests: BTreeSet<(String, String)>,
}

impl TestList {
    /// Builds a list from test names in the form Cargo prints them. A name
    /// with no `::` has no provider and is ignored.
    #[must_use]
    pub fn from_names<I: IntoIterator<Item = String>>(names: I) -> Self {
        let tests = names
            .into_iter()
            .filter_map(|name| {
                let (provider, _) = name.split_once("::")?;
                let (_, test) = name.rsplit_once("::")?;
                Some((provider.to_owned(), test.to_owned()))
            })
            .collect();
        Self { tests }
    }

    /// Builds a list from the output of `cargo test -- --list --format terse`.
    ///
    /// Lines of the form `<name>: test` count; every other line, including
    /// benchmarks and the closing summary, is ignored.
    #[must_use]
    pub fn from_terse(output: &str) -> Self {
        Self::from_names(
            output
                .lines()
                .filter_map(|line| line.strip_suffix(": test"))
                .map(str::to_owned),
        )
    }

    /// Asks Cargo for the tests compiled into `speakmux-providers` in the
    /// repository at `repo_root`, ignored tests included.
    ///
    /// Runs `cargo test -p speakmux-providers --lib --locked -- --list
    /// --format terse`, using the program named by the `CARGO` environment
    /// variable and falling back to `cargo`.
    ///
    /// # Errors
    ///
    /// Returns [`TestListError::Start`] when Cargo cannot be started,
    /// [`TestListError::Failed`] when it exits with a failure (the message
    /// includes the end of Cargo's standard error), and
    /// [`TestListError::Unreadable`] when its output is not UTF-8 text.
    pub fn from_cargo(repo_root: &Path) -> Result<Self, TestListError> {
        let program = env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
        let name = program.to_string_lossy().into_owned();
        let output = Command::new(&program)
            .current_dir(repo_root)
            .args(["test", "-p", PROVIDERS_PACKAGE, "--lib", "--locked"])
            .arg("--manifest-path")
            .arg(repo_root.join("Cargo.toml"))
            .args(["--", "--list", "--format", "terse"])
            .output()
            .map_err(|source| TestListError::Start {
                program: name.clone(),
                source,
            })?;
        let stderr = trim_stderr(&output.stderr);
        if !output.status.success() {
            return Err(TestListError::Failed {
                program: name,
                status: output.status.to_string(),
                stderr,
            });
        }
        match String::from_utf8(output.stdout) {
            Ok(text) => Ok(Self::from_terse(&text)),
            Err(_) => Err(TestListError::Unreadable {
                program: name,
                stderr,
            }),
        }
    }

    /// Whether `provider` has a compiled test whose last name segment is `test`.
    #[must_use]
    pub fn has(&self, provider: &str, test: &str) -> bool {
        self.tests.contains(&(provider.to_owned(), test.to_owned()))
    }

    /// Whether `provider` has a compiled test whose last name segment starts
    /// with `live_`.
    #[must_use]
    pub fn has_live(&self, provider: &str) -> bool {
        self.tests
            .iter()
            .any(|(owner, test)| owner == provider && test.starts_with(LIVE_PREFIX))
    }
}

/// The last part of `stderr`, lossily decoded and trimmed, so that Cargo's
/// closing error lines are kept.
fn trim_stderr(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let text = text.trim();
    if text.is_empty() {
        return "no error output".to_owned();
    }
    let count = text.chars().count();
    if count <= MAX_STDERR_CHARS {
        return text.to_owned();
    }
    let tail: String = text.chars().skip(count - MAX_STDERR_CHARS).collect();
    format!("...{}", tail.trim_start())
}

#[cfg(test)]
mod tests {
    use super::trim_stderr;

    #[test]
    fn short_error_output_is_kept_whole() {
        assert_eq!(trim_stderr(b"  error: no manifest\n"), "error: no manifest");
    }

    #[test]
    fn empty_error_output_is_described() {
        assert_eq!(trim_stderr(b"\n"), "no error output");
    }

    #[test]
    fn long_error_output_keeps_its_end() {
        let long = format!("{}END", "x".repeat(5000));
        let trimmed = trim_stderr(long.as_bytes());
        assert!(trimmed.starts_with("..."));
        assert!(trimmed.ends_with("END"));
        assert!(trimmed.chars().count() < 2100);
    }
}
