//! The settings of the web page's admin, `[admin]`, `[store]` and
//! `[usage]`, and the
//! display names of provider entries and chains.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use std::path::Path;

use config_common::{CHAIN_BODY, PROVIDER, STEP, single};
use speakmux_core::config::{
    AdminConfig, Config, ConfigErrorKind, MAX_DISPLAY_NAME_LENGTH, MAX_PATH_LENGTH,
    MAX_RETENTION_DAYS, StoreConfig, UsageConfig, load,
};

fn loaded(text: &str) -> Config {
    load(text, "config.toml").unwrap()
}

/// A provider entry and a chain, each with the `display_name` given.
fn named(provider: &str, chain: &str) -> String {
    format!(
        "{PROVIDER}display_name = {provider}\n\n[chains.everyday]\n{CHAIN_BODY}\
         display_name = {chain}\n\n[[chains.everyday.steps]]\n{STEP}"
    )
}

#[test]
fn the_defaults_keep_the_admin_on_this_computer_and_the_store_next_to_the_file() {
    let config = loaded("");

    assert_eq!(config.admin, AdminConfig::default());
    assert!(!config.admin.allow_remote);
    assert_eq!(config.store, StoreConfig::default());
    assert_eq!(config.store.path, Path::new("speakmux.db"));
}

#[test]
fn both_tables_are_read() {
    let config = loaded("[admin]\nallow_remote = true\n\n[store]\npath = \"data/gateway.db\"\n");

    assert!(config.admin.allow_remote);
    assert_eq!(config.store.path, Path::new("data/gateway.db"));
}

#[test]
fn the_fields_print_as_the_file_writes_them() {
    let config = loaded("[store]\npath = \"a \\\"b\\\".db\"\n");

    assert_eq!(
        config.admin.fields(),
        [("allow_remote", "false".to_owned())]
    );
    assert_eq!(
        config.store.fields(),
        [("path", "\"a \\\"b\\\".db\"".to_owned())]
    );
}

#[test]
fn a_store_path_that_is_empty_too_long_or_holds_a_control_character_is_refused() {
    let long = "a".repeat(MAX_PATH_LENGTH + 1);
    for path in ["", long.as_str(), "a\\u0007b.db", "a\\nb.db"] {
        let text = format!("[store]\npath = \"{path}\"\n");
        let error = single(&text, ConfigErrorKind::InvalidPath, 2);
        assert!(error.message.contains("`path` of `[store]`"), "{error}");
    }
    let longest = "a".repeat(MAX_PATH_LENGTH);
    assert_eq!(
        loaded(&format!("[store]\npath = \"{longest}\"\n"))
            .store
            .path,
        Path::new(&longest)
    );
}

#[test]
fn an_unknown_key_in_either_table_is_refused() {
    single("[admin]\nremote = true\n", ConfigErrorKind::UnknownKey, 2);
    single("[store]\nfile = \"x.db\"\n", ConfigErrorKind::UnknownKey, 2);
}

#[test]
fn the_usage_log_is_on_and_keeps_90_days_by_default() {
    let config = loaded("");

    assert_eq!(config.usage, UsageConfig::default());
    assert!(config.usage.enabled);
    assert_eq!(config.usage.retention_days, 90);
    assert_eq!(
        config.usage.fields(),
        [
            ("enabled", "true".to_owned()),
            ("retention_days", "90".to_owned()),
            ("inr_per_usd", "92.37".to_owned())
        ]
    );
}

#[test]
fn the_rupee_rate_is_read_and_refused_outside_its_range() {
    let config = loaded("[usage]\ninr_per_usd = 85.5\n");
    assert!((config.usage.inr_per_usd - 85.5).abs() < f64::EPSILON);
    let whole = loaded("[usage]\ninr_per_usd = 90\n");
    assert!((whole.usage.inr_per_usd - 90.0).abs() < f64::EPSILON);

    for rate in ["0", "-1.5", "10000.5", "nan", "inf"] {
        single(
            &format!("[usage]\ninr_per_usd = {rate}\n"),
            ConfigErrorKind::OutOfRange,
            2,
        );
    }
}

#[test]
fn the_usage_table_is_read() {
    let config = loaded("[usage]\nenabled = false\nretention_days = 7\n");

    assert!(!config.usage.enabled);
    assert_eq!(config.usage.retention_days, 7);
}

#[test]
fn a_retention_outside_1_to_ten_years_is_refused() {
    for days in [
        "0".to_owned(),
        (MAX_RETENTION_DAYS + 1).to_string(),
        "-3".to_owned(),
    ] {
        let text = format!("[usage]\nretention_days = {days}\n");
        let error = single(&text, ConfigErrorKind::OutOfRange, 2);
        assert!(
            error.message.contains("`retention_days` of `[usage]`"),
            "{error}"
        );
    }
    let longest = format!("[usage]\nretention_days = {MAX_RETENTION_DAYS}\n");
    assert_eq!(loaded(&longest).usage.retention_days, MAX_RETENTION_DAYS);
    single("[usage]\nkeep_days = 3\n", ConfigErrorKind::UnknownKey, 2);
}

#[test]
fn display_names_are_read_in_any_script() {
    let config = loaded(&named("\"Groq, the fast one\"", "\"रोज़ की आवाज़\""));

    assert_eq!(
        config.providers["groq"].display_name.as_deref(),
        Some("Groq, the fast one")
    );
    assert_eq!(
        config.chains["everyday"].display_name.as_deref(),
        Some("रोज़ की आवाज़")
    );
}

#[test]
fn a_display_name_may_hold_the_joiners_that_devanagari_and_gujarati_need() {
    let config = loaded(&named("\"क्\\u200Dष\"", "\"ક્\\u200Cષ\""));

    assert_eq!(
        config.providers["groq"].display_name.as_deref(),
        Some("क्\u{200D}ष")
    );
    assert_eq!(
        config.chains["everyday"].display_name.as_deref(),
        Some("ક્\u{200C}ષ")
    );
}

#[test]
fn without_a_display_name_there_is_none() {
    let config = loaded(&format!(
        "{PROVIDER}\n[chains.everyday]\n{CHAIN_BODY}\n[[chains.everyday.steps]]\n{STEP}"
    ));

    assert_eq!(config.providers["groq"].display_name, None);
    assert_eq!(config.chains["everyday"].display_name, None);
}

#[test]
fn a_display_name_that_breaks_the_rule_is_refused_without_repeating_it() {
    let long = format!("\"{}\"", "ab".repeat(MAX_DISPLAY_NAME_LENGTH / 2) + "c");
    for bad in [
        "\"\"",
        "\"   \"",
        long.as_str(),
        "\"tab\\there\"",
        "\"right\\u202Eleft\"",
        "\"zero\\u200Bwidth\"",
    ] {
        let text = format!("{PROVIDER}display_name = {bad}\n");
        let error = single(&text, ConfigErrorKind::InvalidDisplayName, 3);
        assert!(error.message.contains("is not shown"), "{error}");
        assert!(!error.message.contains("here\""), "{error}");

        let text = format!(
            "{PROVIDER}\n[chains.everyday]\n{CHAIN_BODY}display_name = {bad}\n\n\
             [[chains.everyday.steps]]\n{STEP}"
        );
        single(&text, ConfigErrorKind::InvalidDisplayName, 7);
    }
    let longest = "ab".repeat(MAX_DISPLAY_NAME_LENGTH / 2);
    let config = loaded(&format!("{PROVIDER}display_name = \"{longest}\"\n"));
    assert_eq!(
        config.providers["groq"].display_name.as_deref(),
        Some(longest.as_str())
    );
}
