//! Which models may be repeated in a message, a list, a header or a log
//! line: the names models really have, and nothing shaped like a key.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::config::{is_shown_model, is_shown_name};

#[test]
fn a_model_with_a_real_name_is_shown() {
    for shown in [
        "whisper-large-v3",
        "Systran/faster-whisper-large-v3",
        "gemini-2.5-flash-preview-tts",
        "canopylabs/orpheus-v1-english",
        "tts_models/multilingual/multi-dataset/xtts_v2",
        "eleven_multilingual_v2",
        "gpt-4o-mini-tts-2025-12-15",
        // A run of 20 characters, and a part of 64.
        &"a".repeat(20),
        &format!("{}abcd", "abcde-fghi_".repeat(6)[..60].to_owned()),
    ] {
        assert!(is_shown_model(shown), "{shown}");
    }
}

#[test]
fn a_model_shaped_like_a_key_is_hidden() {
    let hex = "0123456789abcdef0123456789abcdef";
    for hidden in [
        "gsk_Zq81kLmNoPqRsTuVwXyZ0123456789abcdef",
        "sk-proj-Zq81kLmNoPqRsTuVwXyZ0123456789abcdef",
        "sk-proj-Zq81kLm_NoPqRsTuVwXyZ0123456789-abcdef",
        hex,
        &hex.to_uppercase(),
        "123e4567-e89b-12d3-a456-426614174000",
        "123E4567-E89B-12D3-A456-426614174000",
        // One part that may be a key hides the model, wherever it is.
        "org/gsk_Zq81kLmNoPqRsTuVwXyZ0123456789abcdef",
        "123e4567-e89b-12d3-a456-426614174000/whisper",
        // A run of 21 characters, and a part of 65.
        &"a".repeat(21),
        &format!("{}abcde", "abcde-fghi_".repeat(6)[..60].to_owned()),
    ] {
        assert!(!is_shown_model(hidden), "{hidden}");
    }
}

#[test]
fn a_model_with_another_character_or_an_empty_part_is_hidden() {
    for hidden in [
        "",
        "/",
        "org/",
        "/model",
        "org//model",
        "a model",
        "model:latest",
        "model+key",
        "key=model",
        "mod\u{e8}le",
        "model\n",
    ] {
        assert!(!is_shown_model(hidden), "{hidden:?}");
    }
}

/// The rule for the names of providers and chains is its own.
#[test]
fn the_rule_for_names_is_not_the_rule_for_models() {
    let long_run = "a".repeat(32);
    assert!(is_shown_name(&long_run) && !is_shown_model(&long_run));
    for model in ["Systran", "gemini-2.5-flash"] {
        assert!(!is_shown_name(model) && is_shown_model(model), "{model}");
    }
}
