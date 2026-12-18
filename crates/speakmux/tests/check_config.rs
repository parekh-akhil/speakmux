//! End-to-end checks of `speakmux check-config`: the built binary is run on
//! fixture files.
//!
//! No test depends on the environment it runs in. The fixtures refer to
//! variables that no machine sets, every run removes them from the child
//! process, and a test that needs one set sets it on the child only.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod check_config_common;

use std::path::Path;
use std::process::Command;

use check_config_common::{GATEWAY_KEY, Ran, SECRET, VARIABLES, check, check_in, fixtures, golden};

const VOICES: &str = include_str!("fixtures/check_config/voices.report.txt");
const UNLISTED: &str = include_str!("fixtures/check_config/unlisted_model.report.txt");

#[test]
fn a_valid_file_prints_the_report_and_exits_with_zero() {
    let ran = check("valid.toml", &[VARIABLES[0], GATEWAY_KEY]);

    assert_eq!(ran.stderr, "");
    assert_eq!(ran.stdout, golden());
    assert_eq!(ran.code, Some(0));
    assert!(
        !ran.stdout.contains('\r'),
        "line endings are `\\n` everywhere"
    );
    assert!(ran.stdout.ends_with('\n') && !ran.stdout.ends_with("\n\n"));
}

/// A chain may name a model that the manifest of the provider's kind does
/// not list: the provider may have it all the same. The report warns of each
/// once per chain, does not show one that may be a key, and the exit code
/// stays 0.
#[test]
fn a_model_the_manifest_does_not_list_is_a_warning() {
    let ran = check("unlisted_model.toml", &[VARIABLES[0], VARIABLES[2]]);

    assert_eq!(ran.stderr, "");
    assert_eq!(ran.stdout, UNLISTED.replace("\r\n", "\n"));
    assert_eq!(ran.code, Some(0));
    assert_eq!(ran.stdout.matches("Warning: ").count(), 3);
    assert!(!ran.stdout.contains("gsk_"), "{}", ran.stdout);
    assert!(!golden().contains("Warning"));
}

/// Voices and languages are printed with their origin, the mistakes that a
/// valid file may hold are warned of, and the exit code stays 0.
#[test]
fn voices_and_languages_are_reported_and_their_warnings_do_not_fail_the_check() {
    let ran = check("voices.toml", &[VARIABLES[0]]);

    assert_eq!(ran.stderr, "");
    assert_eq!(ran.stdout, VOICES.replace("\r\n", "\n"));
    assert_eq!(ran.code, Some(0));
    assert_eq!(ran.stdout.matches("Warning: ").count(), 3);
}

/// The configuration page shows how the report starts. What it shows is
/// the start of the golden report, line for line.
#[test]
fn the_report_the_configuration_page_shows_is_the_start_of_the_golden_report() {
    let page = include_str!("../../../docs/configuration.md").replace("\r\n", "\n");
    let (_, after) = page.split_once("```text\n").unwrap();
    let (shown, _) = after.split_once("```").unwrap();

    assert!(shown.lines().count() > 20, "the page shows a report");
    assert!(golden().starts_with(shown), "{shown}");
}

/// The example of decision record 0005, which a test of the configuration
/// holds to the text of the record, is checked as written: its kinds exist
/// and serve its chain, and the one thing it lacks to be served is a gateway
/// key, because the record shows the routing part of a file.
#[test]
fn the_example_of_the_routing_record_lacks_only_a_gateway_key() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../speakmux-core/tests/fixtures/config/record_example.toml");

    let ran = check(example.to_str().unwrap(), &[]);

    assert_eq!(ran.code, Some(1));
    assert_eq!(ran.stdout, "");
    let errors = ran.errors();
    assert_eq!(errors.len(), 1, "{}", ran.stderr);
    assert!(
        errors[0].contains(": authentication is on"),
        "{}",
        errors[0]
    );
}

/// Writes `text` as `name` in a directory of its own and checks it there.
fn check_text(name: &str, text: &str) -> Ran {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("check_config_text");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name), text).unwrap();
    check_in(&dir, &["--config", name], &[])
}

/// With authentication on, a file that lists no gateway key could not be
/// served: the check fails and says how to fix it. The same file with
/// authentication off on a loopback address passes.
#[test]
fn authentication_on_without_a_gateway_key_is_an_error() {
    let routing = "[providers.groq]\ncredentials = [\"env:SPEAKMUX_CHECK_FIXTURE_KEY_1\"]\n";

    let refused = check_text("no_keys.toml", routing);

    assert_eq!(refused.code, Some(1));
    assert_eq!(refused.stdout, "");
    assert_eq!(
        refused.errors(),
        [
            "no_keys.toml: authentication is on (`enabled` in `[server.auth]`, `true` by \
             default) and no gateway key is listed, so the server could not start: write `keys \
             = [\"env:NAME\"]` in `[server.auth]`, or `enabled = false` there while `listen` is \
             a loopback address (127.0.0.0/8, ::1 or localhost)"
        ]
    );

    let open = format!(
        "{routing}\n[server]\nlisten = \"127.0.0.1:8080\"\n\n[server.auth]\nenabled = false\n"
    );
    let served = check_text("open.toml", &open);
    assert_eq!(served.stderr, "");
    assert_eq!(served.code, Some(0));
}

#[test]
fn no_secret_is_printed() {
    let ran = check("valid.toml", &VARIABLES);

    assert_eq!(ran.code, Some(0));
    assert!(!ran.stdout.contains(SECRET) && !ran.stderr.contains(SECRET));
    for variable in VARIABLES {
        assert!(
            ran.stdout.contains(&format!("env:{variable} is set")),
            "{variable}"
        );
    }
    assert!(ran.stdout.contains("Environment variables: all 4 are set"));

    // Nor when the file is refused.
    let refused = check("two_errors.toml", &VARIABLES);
    assert_eq!(refused.code, Some(1));
    assert!(!refused.stdout.contains(SECRET) && !refused.stderr.contains(SECRET));
}

/// The last line of the report when `serve` would miss the variables of
/// `count` gateway keys and credentials.
fn refusing(count: usize) -> String {
    format!(
        "`serve` will refuse to start while the variables of {count} gateway keys and \
         credentials are not set.\n"
    )
}

#[test]
fn a_credential_that_is_not_set_is_reported_and_is_not_an_error() {
    let ran = check("valid.toml", &[GATEWAY_KEY]);

    assert_eq!(ran.code, Some(0), "the check may run on another machine");
    assert_eq!(ran.stderr, "");
    for variable in &VARIABLES[..3] {
        assert!(
            ran.stdout.contains(&format!("env:{variable} is not set")),
            "{variable}"
        );
    }
    assert!(ran.stdout.ends_with(&format!(
        "Environment variables not set (3 of 4): SPEAKMUX_CHECK_FIXTURE_KEY_1, \
         SPEAKMUX_CHECK_FIXTURE_KEY_2, SPEAKMUX_CHECK_FIXTURE_KEY_3\n{}",
        refusing(3)
    )));
    // A variable set to nothing but spaces is not set either.
    let mut command = Command::new(env!("CARGO_BIN_EXE_speakmux"));
    command
        .current_dir(fixtures())
        .args(["check-config", "--config", "default/config.toml"])
        .env(VARIABLES[0], "  ");
    let blank = Ran::of(command.output().unwrap());
    assert_eq!(blank.code, Some(0));
    assert!(
        blank.stdout.contains("KEY_1 is not set"),
        "{}",
        blank.stdout
    );
}

/// A gateway key whose variable is not set is treated as a credential is:
/// reported as not set, counted in the last line, and not an error. The
/// report names the variable and never a value.
#[test]
fn a_gateway_key_that_is_not_set_is_reported_and_is_not_an_error() {
    let ran = check("valid.toml", &VARIABLES[..3]);

    assert_eq!(ran.code, Some(0));
    assert_eq!(ran.stderr, "");
    assert!(
        ran.stdout
            .contains(&format!("      env:{GATEWAY_KEY} is not set\n"))
    );
    assert!(ran.stdout.ends_with(&format!(
        "Environment variables not set (1 of 4): {GATEWAY_KEY}\n`serve` will refuse to start \
         while the variable of 1 gateway key or credential is not set.\n"
    )));
    assert!(!ran.stdout.contains(SECRET));

    // A variable set to nothing but spaces is not set either.
    let mut command = Command::new(env!("CARGO_BIN_EXE_speakmux"));
    command
        .current_dir(fixtures())
        .args(["check-config", "--config", "valid.toml"])
        .env(GATEWAY_KEY, "  ");
    let blank = Ran::of(command.output().unwrap());
    assert_eq!(blank.code, Some(0));
    assert!(blank.stdout.ends_with(&refusing(4)), "{}", blank.stdout);
}
