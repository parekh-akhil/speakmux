//! Checking the text of a configuration without a file or a process.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use super::check;

const VALID: &str = include_str!("../tests/fixtures/check_config/valid.toml");

fn nothing_set() -> BTreeMap<String, String> {
    BTreeMap::new()
}

#[test]
fn a_valid_text_gives_the_report() {
    let report = check(VALID, "any name.toml", &nothing_set()).unwrap();

    assert!(report.starts_with("Providers (2)\n"), "{report}");
    assert!(
        !report.contains("any name.toml"),
        "the report names no file"
    );
}

#[test]
fn what_load_refuses_comes_first_and_alone() {
    // A value out of range and a kind no adapter has: the kind is checked
    // only once the file loads.
    let text = "[providers.mystery]\ncredentials = [\"env:A\"]\n\n[retry]\nmax_attempts = 0\n";

    let problems = check(text, "c.toml", &nothing_set()).unwrap_err();

    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("c.toml:5:16: "), "{problems:?}");
}

#[test]
fn provider_problems_are_in_file_order_with_the_file_name_as_given() {
    let text = "[providers.zeta]\ncredentials = [\"env:A\"]\n\n[providers.groq]\n\
                base_url = \"https://example.test/v1\"\ncredentials = [\"env:B\"]\n\n\
                [providers.alpha]\nkind = \"openai_compatible\"\ncredentials = [\"env:C\"]\n";

    let file = r"dir\my config.toml";
    let problems = check(text, file, &nothing_set()).unwrap_err();

    assert_eq!(
        problems,
        [
            format!(
                "{file}:1:12: provider `zeta`: no adapter has the kind `zeta`; the known kinds \
                 are `groq`, `openai_compatible`"
            ),
            format!(
                "{file}:4:12: provider `groq`: kind `groq` has a fixed address and takes no \
                 `base_url`"
            ),
            format!("{file}:8:12: provider `alpha`: kind `openai_compatible` needs a `base_url`"),
        ]
    );
}

#[test]
fn a_base_url_is_never_repeated_in_a_problem() {
    let text = "[providers.groq]\nbase_url = \"https://secret-host.example.test/v1\"\n\
                credentials = [\"env:B\"]\n";

    let problems = check(text, "c.toml", &nothing_set()).unwrap_err();

    assert_eq!(problems.len(), 1);
    assert!(!problems[0].contains("secret-host"), "{problems:?}");
}
