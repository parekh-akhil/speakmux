//! Which voices may be repeated in a report or a log line: the names voices
//! really have, with a space between words, and nothing shaped like a key.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::config::is_shown_voice;

#[test]
fn a_voice_with_a_real_name_is_shown() {
    for shown in [
        "troy",
        "abdullah",
        "alloy",
        "Aoede",
        "en-US-AvaNeural",
        "hi-IN-SwaraNeural",
        "en_US-lessac-medium",
        "Jenny Neural",
        "Google US English",
        "saarika:v2.5",
        // Four words, and a run of 20 characters.
        "one two three four",
        &"a".repeat(20),
    ] {
        assert!(is_shown_voice(shown), "{shown}");
    }
}

#[test]
fn a_voice_shaped_like_a_key_is_hidden() {
    let hex = "0123456789abcdef0123456789abcdef";
    for hidden in [
        "gsk_Zq81kLmNoPqRsTuVwXyZ0123456789abcdef",
        "sk-proj-Zq81kLmNoPqRsTuVwXyZ0123456789abcdef",
        "sk-ZQ.voice-marker",
        "Jenny sk-ZQ.voice-marker",
        hex,
        "123e4567-e89b-12d3-a456-426614174000",
        "Jenny 123e4567-e89b-12d3-a456-426614174000",
        &"a".repeat(21),
    ] {
        assert!(!is_shown_voice(hidden), "{hidden}");
    }
}

/// A text with more than a name's few words, odd spacing, a character a
/// name does not use or invisible characters is not shown.
#[test]
fn a_voice_that_is_not_a_short_name_is_hidden() {
    for hidden in [
        "",
        " ",
        " troy",
        "troy ",
        "two  spaces",
        "one two three four five",
        "tab\tseparated",
        "new\nline",
        "voice/with/slashes",
        "Microsoft Server (en-US, AriaNeural)",
        "Am\u{e9}lie",
        "zero\u{200b}width",
        // Four words of 17 characters make 71, which is more than 64.
        &[
            "a".repeat(17),
            "b".repeat(17),
            "c".repeat(17),
            "d".repeat(17),
        ]
        .join(" "),
    ] {
        assert!(!is_shown_voice(hidden), "{hidden:?}");
    }
}
