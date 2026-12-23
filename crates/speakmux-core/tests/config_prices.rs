//! `[prices]`, the owner's prices of models, and `[billing]`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use config_common::{PROVIDER, errors, single};
use speakmux_core::config::{BillingConfig, Config, ConfigErrorKind, load};
use speakmux_core::manifest::{Date, PriceUnit, TokenRates};

fn loaded(text: &str) -> Config {
    load(text, "config.toml").unwrap()
}

/// The `groq` entry and one price of `[prices]` for `target` with `body`.
fn priced(target: &str, body: &str) -> String {
    format!("{PROVIDER}\n[prices.\"{target}\"]\n{body}")
}

#[test]
fn without_the_tables_there_are_no_prices_and_billing_is_read() {
    let config = loaded("");

    assert!(config.prices.is_empty());
    assert_eq!(config.billing, BillingConfig::default());
    assert!(config.billing.deepgram);
}

#[test]
fn a_flat_price_is_read_with_its_day_and_no_source() {
    let config = loaded(&priced(
        "groq/whisper-large-v3",
        "unit = \"usd_per_audio_hour\"\namount = 0.111\nmin_billed_seconds = 10\n\
         prompt_addon = 0.02\nas_of = \"2026-12-21\"\n",
    ));

    let price = config.prices.get("groq", "whisper-large-v3").unwrap();
    assert_eq!(price.unit, PriceUnit::UsdPerAudioHour);
    assert!((price.amount - 0.111).abs() < 1e-12);
    assert_eq!(price.min_billed_seconds, Some(10));
    assert_eq!(price.prompt_addon, Some(0.02));
    assert_eq!(price.as_of, Date::constant(2026, 12, 21));
    assert_eq!(price.source, "");
    assert_eq!(config.prices.get("groq", "whisper-large-v3-turbo"), None);
}

#[test]
fn a_model_with_a_slash_and_a_price_per_token_are_read() {
    let config = loaded(&priced(
        "groq/canopylabs/orpheus-v1-english",
        "unit = \"usd_per_million_tokens\"\ntokens = { text_in = 0.5, audio_out = 10.0 }\n\
         as_of = \"2026-12-21\"\n",
    ));

    let price = config
        .prices
        .get("groq", "canopylabs/orpheus-v1-english")
        .unwrap();
    assert_eq!(
        price.tokens,
        Some(TokenRates {
            text_in: Some(0.5),
            audio_out: Some(10.0),
            ..TokenRates::default()
        })
    );
    assert_eq!(config.prices.iter().count(), 1);
}

#[test]
fn a_price_in_rupees_is_read() {
    let config = loaded(&priced(
        "groq/m",
        "unit = \"inr_per_million_chars\"\namount = 1800\nas_of = \"2026-12-21\"\n",
    ));

    assert!(config.prices.get("groq", "m").unwrap().unit.in_rupees());
}

#[test]
fn a_price_for_an_entry_the_file_does_not_have_is_refused() {
    let text = "[prices.\"other/m\"]\nunit = \"usd_per_audio_hour\"\namount = 1\n\
                as_of = \"2026-12-21\"\n";
    let error = single(text, ConfigErrorKind::UnknownProvider, 1);
    assert!(error.message.contains("`other`"), "{error}");
}

#[test]
fn a_key_that_is_not_a_target_is_refused() {
    for target in ["groq", "groq/", "/m", "groq/a b"] {
        let errors = errors(&priced(
            target,
            "unit = \"usd_per_audio_hour\"\namount = 1\nas_of = \"2026-12-21\"\n",
        ));
        assert_eq!(errors.len(), 1, "{target}: {errors:?}");
        assert_eq!(errors[0].kind, ConfigErrorKind::InvalidTarget, "{target}");
    }
}

#[test]
fn a_unit_no_price_has_is_refused_with_the_units() {
    let error = single(
        &priced(
            "groq/m",
            "unit = \"eur_per_audio_hour\"\namount = 1\nas_of = \"2026-12-21\"\n",
        ),
        ConfigErrorKind::UnknownUnit,
        5,
    );
    assert!(
        error.message.contains("`usd_per_million_tokens`"),
        "{error}"
    );
}

#[test]
fn a_price_needs_a_unit_and_a_day() {
    let kinds: Vec<_> = errors(&priced("groq/m", "amount = 1\n"))
        .iter()
        .map(|error| error.kind)
        .collect();
    assert_eq!(
        kinds,
        [ConfigErrorKind::MissingKey, ConfigErrorKind::MissingKey]
    );
}

#[test]
fn a_day_that_is_not_a_date_is_refused() {
    for day in ["\"21-12-2026\"", "\"2026-02-30\"", "\"today\""] {
        let text = priced(
            "groq/m",
            &format!("unit = \"usd_per_audio_hour\"\namount = 1\nas_of = {day}\n"),
        );
        single(&text, ConfigErrorKind::InvalidDate, 7);
    }
}

#[test]
fn an_amount_out_of_range_is_refused() {
    for amount in ["-1", "nan", "inf", "1000001"] {
        let text = priced(
            "groq/m",
            &format!("unit = \"usd_per_audio_hour\"\namount = {amount}\nas_of = \"2026-12-21\"\n"),
        );
        single(&text, ConfigErrorKind::OutOfRange, 6);
    }
}

#[test]
fn fields_that_do_not_go_with_the_unit_are_refused() {
    for body in [
        "unit = \"usd_per_million_tokens\"\namount = 1\ntokens = { text_in = 1 }\n",
        "unit = \"usd_per_million_tokens\"\n",
        "unit = \"usd_per_million_tokens\"\ntokens = {}\n",
        "unit = \"usd_per_audio_hour\"\namount = 1\ntokens = { text_in = 1 }\n",
        "unit = \"usd_per_audio_hour\"\n",
        "unit = \"usd_per_million_chars\"\namount = 1\nprompt_addon = 1\n",
        "unit = \"usd_per_million_chars\"\namount = 1\nmin_billed_seconds = 10\n",
    ] {
        let text = priced("groq/m", &format!("{body}as_of = \"2026-12-21\"\n"));
        let errors = errors(&text);
        assert!(!errors.is_empty(), "{body}");
        assert!(
            errors
                .iter()
                .all(|error| error.kind == ConfigErrorKind::InvalidPrice),
            "{body}: {errors:?}"
        );
    }
}

#[test]
fn a_field_no_price_has_is_refused() {
    let text = priced(
        "groq/m",
        "unit = \"usd_per_audio_hour\"\namount = 1\nas_of = \"2026-12-21\"\nsource = \"x\"\n",
    );
    single(&text, ConfigErrorKind::UnknownKey, 8);
}

#[test]
fn billing_of_deepgram_may_be_turned_off() {
    let config = loaded("[billing]\ndeepgram = false\n");

    assert!(!config.billing.deepgram);
    assert_eq!(config.billing.fields(), [("deepgram", "false".to_owned())]);
}
