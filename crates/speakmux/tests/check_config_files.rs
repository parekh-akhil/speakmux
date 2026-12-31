//! End-to-end checks of `speakmux check-config` on the file it is given:
//! errors in it, a file that is missing or a directory, the default file and
//! Windows line endings; and its help and a wrong argument.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod check_config_common;

use std::path::Path;
use std::process::Command;

use check_config_common::{GATEWAY_KEY, Ran, VARIABLES, check, check_in, fixtures, golden, home};

#[test]
fn every_value_error_is_printed_with_its_position_and_the_exit_code_is_one() {
    let ran = check("two_errors.toml", &[]);

    assert_eq!(ran.code, Some(1));
    assert_eq!(ran.stdout, "", "no report for a file that is refused");
    let errors = ran.errors();
    assert_eq!(errors.len(), 2, "{}", ran.stderr);
    assert!(
        errors[0].starts_with("two_errors.toml:5:16: `max_attempts`"),
        "{}",
        errors[0]
    );
    assert!(
        errors[1].starts_with("two_errors.toml:9:15: `deadline_ms`"),
        "{}",
        errors[1]
    );
}

#[test]
fn a_provider_kind_that_no_adapter_has_is_an_error_at_its_entry() {
    let ran = check("unknown_kind.toml", &[]);

    assert_eq!(ran.code, Some(1));
    assert_eq!(ran.stdout, "");
    assert_eq!(
        ran.errors(),
        [
            "unknown_kind.toml:1:12: provider `mystery`: no adapter has the kind `mystery`; \
             the known kinds are `deepgram`, `gemini`, `gnani`, `groq`, `local`, `openai`, \
             `openai_compatible`, `sarvam`",
            "unknown_kind.toml:4:12: provider `local`: kind `openai_compatible` needs a \
             `base_url`",
        ]
    );
}

#[test]
fn a_file_that_is_not_toml_is_one_error_with_its_position() {
    let ran = check("syntax.toml", &[]);

    assert_eq!(ran.code, Some(1));
    assert_eq!(ran.stdout, "");
    let errors = ran.errors();
    assert_eq!(errors.len(), 1, "{}", ran.stderr);
    assert!(errors[0].starts_with("syntax.toml:1:16: "), "{}", errors[0]);
}

#[test]
fn a_missing_file_is_an_error_that_names_the_path_as_given() {
    let ran = check("nowhere/missing.toml", &[]);

    assert_eq!(ran.code, Some(1));
    assert_eq!(ran.stdout, "");
    assert_eq!(
        ran.errors(),
        ["nowhere/missing.toml: no such file; `--config <PATH>` names the file to read"]
    );
}

#[test]
fn a_directory_is_not_a_configuration_file() {
    let ran = check("default", &[]);

    assert_eq!(ran.code, Some(1));
    assert_eq!(ran.stdout, "");
    // The same words on every platform, not the operating system's.
    assert_eq!(
        ran.errors(),
        ["default: this is a directory; `--config <PATH>` names the file to read"]
    );
}

#[test]
fn without_config_the_file_is_config_toml_in_the_home_folder() {
    let found = check_in(&fixtures(), &[], &[]);
    assert_eq!(found.code, Some(0), "{}", found.stderr);
    assert!(
        found.stdout.starts_with("Providers (1)\n"),
        "{}",
        found.stdout
    );

    // The fixtures directory itself has no `config.toml`, and a file in the
    // current folder is not read, only pointed out.
    let missing = |current: &Path| {
        let output = Command::new(env!("CARGO_BIN_EXE_speakmux"))
            .arg("check-config")
            .current_dir(current)
            .env("SPEAKMUX_HOME", fixtures())
            .output()
            .unwrap();
        Ran::of(output)
    };
    let file = fixtures().join("config.toml");
    let nowhere = missing(&fixtures());
    assert_eq!(nowhere.code, Some(1));
    assert_eq!(
        nowhere.errors(),
        [format!(
            "{}: no such file; `speakmux setup` makes it, and `--config <PATH>` names \
             another file",
            file.display()
        )]
    );
    assert_eq!(
        missing(&home()).errors(),
        [format!(
            "{}: no such file; this folder has a `config.toml`: add `--config config.toml` to \
             use it",
            file.display()
        )]
    );
}

#[test]
fn a_file_with_windows_line_endings_gives_the_same_report() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("check_config_crlf");
    std::fs::create_dir_all(&dir).unwrap();
    let text = std::fs::read_to_string(fixtures().join("valid.toml")).unwrap();
    let crlf = text.replace("\r\n", "\n").replace('\n', "\r\n");
    std::fs::write(dir.join("crlf.toml"), format!("\u{feff}{crlf}")).unwrap();

    let ran = check_in(
        &dir,
        &["--config", "crlf.toml"],
        &[VARIABLES[0], GATEWAY_KEY],
    );

    assert_eq!(ran.stderr, "");
    assert_eq!(ran.stdout, golden());
    assert_eq!(ran.code, Some(0));
}

#[test]
fn help_says_where_the_file_comes_from_and_what_the_exit_codes_mean() {
    let ran = check_in(&fixtures(), &["--help"], &[]);

    assert_eq!(ran.code, Some(0));
    // The help is wrapped to a width: compare without the line breaks.
    let help = ran.stdout.split_whitespace().collect::<Vec<_>>().join(" ");
    for part in [
        "--config <PATH>",
        "config.toml",
        "exit code",
        "standard error",
        "No secret is resolved or printed",
        "(default N)",
        "gateway key",
    ] {
        assert!(help.contains(part), "`{part}` in:\n{}", ran.stdout);
    }
}

#[test]
fn an_unknown_argument_is_a_usage_error() {
    let ran = check_in(&fixtures(), &["--no-such-flag"], &[]);

    assert_eq!(ran.code, Some(2));
    assert_eq!(ran.stdout, "");
}
