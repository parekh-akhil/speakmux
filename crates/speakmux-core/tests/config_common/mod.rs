//! Helpers shared by the tests of configuration files that must not load.
//! Not every test file uses every helper.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, dead_code)]

use speakmux_core::config::{ConfigError, ConfigErrorKind, load};

/// Two lines that configure the provider `groq`.
pub const PROVIDER: &str = "[providers.groq]\ncredentials = [\"env:GROQ_KEY\"]\n";

/// The keys a chain cannot do without.
pub const CHAIN_BODY: &str = "kind = \"stt\"\ndeadline_ms = 1000\n";

/// A step with one target of the provider `groq`.
pub const STEP: &str = "targets = [\"groq/whisper\"]\n";

/// The table that turns authentication off, which the default `listen`
/// allows. A file that does not write it needs a gateway key.
pub const OPEN: &str = "[server.auth]\nenabled = false\n";

/// `text` with authentication off: `OPEN` after it, unless it writes a
/// `[server…]` table itself. What comes before keeps its lines and columns.
pub fn open(text: &str) -> String {
    if text.contains("[server") {
        text.to_owned()
    } else {
        format!("{text}\n{OPEN}")
    }
}

/// Every error of `text`, which must not load, with authentication off
/// unless `text` writes a `[server…]` table (see [`open`]).
pub fn errors(text: &str) -> Vec<ConfigError> {
    load(&open(text), "config.toml")
        .unwrap_err()
        .into_iter()
        .collect()
}

/// Loads `text`, expects exactly one error of `kind` on `line`, and returns it.
pub fn single(text: &str, kind: ConfigErrorKind, line: usize) -> ConfigError {
    let found = errors(text);
    assert_eq!(found.len(), 1, "expected one error: {found:?}");
    let error = found.into_iter().next().unwrap();
    assert_eq!(error.kind, kind, "{error}");
    assert_eq!(error.position.map(|at| at.line), Some(line), "{error}");
    assert_eq!(error.file.as_deref(), Some("config.toml"));
    assert!(!error.message.is_empty());
    error
}

/// `PROVIDER` followed by a chain named `c` whose table holds `body`, with one
/// step whose table holds `step`. The chain header is line 3, `body` starts on
/// line 4.
pub fn chain(body: &str, step: &str) -> String {
    format!("{PROVIDER}[chains.c]\n{body}[[chains.c.steps]]\n{step}")
}
