//! Helpers shared by the end-to-end checks of `speakmux check-config`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The variables the fixtures refer to: three credentials and, last, the
/// gateway key of `valid.toml`.
pub const VARIABLES: [&str; 4] = [
    "SPEAKMUX_CHECK_FIXTURE_KEY_1",
    "SPEAKMUX_CHECK_FIXTURE_KEY_2",
    "SPEAKMUX_CHECK_FIXTURE_KEY_3",
    GATEWAY_KEY,
];

/// The variable of the gateway key of `valid.toml`. Authentication is on
/// there, so the file passes only where it is set.
pub const GATEWAY_KEY: &str = "SPEAKMUX_CHECK_FIXTURE_GATEWAY_KEY";

/// The variables that name a proxy, which the report says are set.
pub const PROXY_VARIABLES: [&str; 6] = [
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "ALL_PROXY",
    "all_proxy",
];

/// A value no output may ever hold.
pub const SECRET: &str = "sk-check-config-secret-0123456789";

pub const GOLDEN: &str = include_str!("../fixtures/check_config/valid.report.txt");

pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/check_config")
}

/// What one run of the command gave.
pub struct Ran {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Ran {
    pub fn of(output: Output) -> Self {
        Self {
            code: output.status.code(),
            stdout: String::from_utf8(output.stdout).expect("utf-8 on standard output"),
            stderr: String::from_utf8(output.stderr).expect("utf-8 on standard error"),
        }
    }

    /// The lines of standard error.
    pub fn errors(&self) -> Vec<&str> {
        self.stderr.lines().collect()
    }
}

/// Runs `speakmux check-config` with `args` in the directory `dir`, with the
/// variables in `set` set to a secret and the other fixture variables unset.
pub fn check_in(dir: &Path, args: &[&str], set: &[&str]) -> Ran {
    let mut command = Command::new(env!("CARGO_BIN_EXE_speakmux"));
    command.current_dir(dir).arg("check-config").args(args);
    // Whoever runs the tests may have settings of their own.
    command.env("SPEAKMUX_HOME", home());
    for variable in VARIABLES.iter().chain(&PROXY_VARIABLES) {
        command.env_remove(variable);
    }
    for variable in set {
        command.env(variable, SECRET);
    }
    Ran::of(command.output().expect("the binary runs"))
}

/// The home folder of speakmux in these checks, which holds a
/// `config.toml`.
pub fn home() -> PathBuf {
    fixtures().join("default")
}

pub fn check(file: &str, set: &[&str]) -> Ran {
    check_in(&fixtures(), &["--config", file], set)
}

/// The golden report as the binary prints it: a checkout may have turned
/// the line endings of the file into those of the platform.
pub fn golden() -> String {
    GOLDEN.replace("\r\n", "\n")
}
