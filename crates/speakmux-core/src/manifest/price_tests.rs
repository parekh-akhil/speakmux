//! How a price turns what a request used into an estimate.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::{Basis, Billed, Estimate, Price, PriceUnit, TokenRates};
use crate::manifest::{Date, Kind};
use crate::speech::Tokens;

fn price(amount: f64, unit: PriceUnit) -> Price {
    Price {
        amount,
        unit,
        tokens: None,
        min_billed_seconds: None,
        prompt_addon: None,
        as_of: Date::constant(2026, 12, 21),
        source: "https://example.com/pricing".to_owned(),
    }
}

fn audio(kind: Kind, seconds: f64) -> Billed {
    Billed {
        kind,
        audio_seconds: Some(seconds),
        characters: None,
        tokens: None,
        prompted: false,
    }
}

fn close(estimate: Option<Estimate>, usd: f64) -> Estimate {
    let estimate = estimate.expect("an estimate");
    assert!(
        (estimate.usd - usd).abs() < 1e-12,
        "{} is not {usd}",
        estimate.usd
    );
    estimate
}

#[test]
fn an_hourly_price_counts_the_audio() {
    let hourly = price(0.04, PriceUnit::UsdPerAudioHour);
    let estimate = close(hourly.estimate(&audio(Kind::Stt, 1_800.0), 0.0), 0.02);
    assert_eq!(estimate.basis, Basis::Length);
    assert_eq!(estimate.inr_per_usd, None);
    let no_length = Billed {
        audio_seconds: None,
        ..audio(Kind::Stt, 0.0)
    };
    assert_eq!(hourly.estimate(&no_length, 0.0), None);
}

#[test]
fn a_short_request_is_billed_at_the_least_length() {
    let mut hourly = price(0.36, PriceUnit::UsdPerAudioHour);
    hourly.min_billed_seconds = Some(10);
    close(hourly.estimate(&audio(Kind::Stt, 4.0), 0.0), 0.001);
    close(hourly.estimate(&audio(Kind::Stt, 20.0), 0.0), 0.002);
}

#[test]
fn a_prompt_adds_its_rate() {
    let mut hourly = price(0.258, PriceUnit::UsdPerAudioHour);
    hourly.prompt_addon = Some(0.078);
    close(hourly.estimate(&audio(Kind::Stt, 3_600.0), 0.0), 0.258);
    let prompted = Billed {
        prompted: true,
        ..audio(Kind::Stt, 3_600.0)
    };
    close(hourly.estimate(&prompted, 0.0), 0.336);
}

#[test]
fn a_price_per_million_characters_counts_the_text() {
    let per_million = price(22.0, PriceUnit::UsdPerMillionChars);
    let text = Billed {
        characters: Some(1_000),
        ..audio(Kind::Tts, 9.0)
    };
    close(per_million.estimate(&text, 0.0), 0.022);
    assert_eq!(per_million.estimate(&audio(Kind::Tts, 9.0), 0.0), None);
}

#[test]
fn rupees_are_converted_at_the_rate() {
    let hourly = price(20.0, PriceUnit::InrPerAudioHour);
    let estimate = close(hourly.estimate(&audio(Kind::Stt, 3_600.0), 80.0), 0.25);
    assert_eq!(estimate.inr_per_usd, Some(80.0));
    let per_million = price(1_800.0, PriceUnit::InrPerMillionChars);
    let text = Billed {
        characters: Some(10_000),
        ..audio(Kind::Tts, 1.0)
    };
    close(per_million.estimate(&text, 90.0), 0.2);
    for rate in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(hourly.estimate(&audio(Kind::Stt, 60.0), rate), None);
    }
}

fn tokens() -> Price {
    Price {
        tokens: Some(TokenRates {
            audio_in: Some(2.0),
            text_in: None,
            audio_out: Some(9.0),
            text_out: Some(12.0),
        }),
        ..price(0.0, PriceUnit::UsdPerMillionTokens)
    }
}

#[test]
fn a_price_per_token_counts_what_the_provider_reported() {
    let reported = Billed {
        tokens: Some(Tokens {
            audio_in: 1_000_000,
            text_in: 5,
            audio_out: 0,
            text_out: 500_000,
        }),
        ..audio(Kind::Stt, 1.0)
    };
    let estimate = close(tokens().estimate(&reported, 0.0), 8.0);
    assert_eq!(estimate.basis, Basis::Tokens);
}

#[test]
fn without_counts_a_transcription_is_worked_out_from_its_length() {
    // One minute: 1,500 audio tokens read, 175 text tokens written.
    let estimate = close(
        tokens().estimate(&audio(Kind::Stt, 60.0), 0.0),
        (1_500.0 * 2.0 + 175.0 * 12.0) / 1_000_000.0,
    );
    assert_eq!(estimate.basis, Basis::TokensFromLength);
}

#[test]
fn without_counts_a_synthesis_is_worked_out_from_its_speech_and_text() {
    let mut rates = tokens();
    if let Some(table) = rates.tokens.as_mut() {
        table.text_in = Some(1.0);
    }
    let spoken = Billed {
        characters: Some(400),
        ..audio(Kind::Tts, 10.0)
    };
    close(
        rates.estimate(&spoken, 0.0),
        (250.0 * 9.0 + 100.0 * 1.0) / 1_000_000.0,
    );
    let no_length = Billed {
        audio_seconds: None,
        ..spoken
    };
    assert_eq!(rates.estimate(&no_length, 0.0), None);
}

#[test]
fn a_price_per_token_without_rates_gives_no_estimate() {
    let bare = price(0.0, PriceUnit::UsdPerMillionTokens);
    assert_eq!(bare.estimate(&audio(Kind::Stt, 60.0), 0.0), None);
}

#[test]
fn the_rates_list_the_ones_set() {
    let listed = tokens().tokens.map(|rates| rates.listed());
    assert_eq!(
        listed,
        Some(vec![
            ("audio_in", 2.0),
            ("audio_out", 9.0),
            ("text_out", 12.0)
        ])
    );
}
