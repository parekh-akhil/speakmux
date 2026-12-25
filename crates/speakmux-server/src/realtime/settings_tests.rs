//! What a `session.update` may say, and what is said of one that may not.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::*;

/// A session with `input` as the settings of its audio.
fn read(input: Value) -> Result<Settings, ApiError> {
    Settings::read(Some(
        &json!({ "type": "transcription", "audio": { "input": input } }),
    ))
}

fn asking(transcription: Value) -> Result<Settings, ApiError> {
    read(json!({ "transcription": transcription }))
}

/// The code and the field of an error.
fn fault(result: Result<Settings, ApiError>) -> (String, String) {
    let error = result.unwrap_err().object();
    let part = |name: &str| error[name].as_str().unwrap().to_owned();
    (part("code"), part("param"))
}

#[test]
fn a_model_alone_gets_the_defaults_of_openai() {
    let settings = asking(json!({ "model": "listen" })).unwrap();

    assert_eq!(
        settings,
        Settings {
            model: "listen".to_owned(),
            language: None,
            prompt: None,
            sample_rate: 24_000,
            turns: Turns::Detected {
                silence_ms: Some(500),
                optional: true,
            },
        }
    );
}

#[test]
fn every_setting_is_read_and_said_again() {
    let input = json!({
        "format": { "type": "audio/pcm", "rate": 16_000 },
        "noise_reduction": { "type": "near_field" },
        "transcription": {
            "model": "listen",
            "language": "hi",
            "prompt": "Priya Deshmukh",
            "keywords": ["Ahmedabad", " ", "AC-42"],
            "delay": "low",
        },
        "turn_detection": null,
    });

    let settings = read(input).unwrap();

    assert_eq!(settings.language.as_deref(), Some("hi"));
    assert_eq!(
        settings.prompt.as_deref(),
        Some("Priya Deshmukh, Ahmedabad, AC-42")
    );
    assert_eq!(settings.turns, Turns::Committed);
    let shown = settings.shown(true);
    assert_eq!(shown["format"]["rate"], 16_000);
    assert_eq!(shown["transcription"]["model"], "listen");
    assert_eq!(shown["turn_detection"], Value::Null);
    let again = read(json!({
        "format": shown["format"],
        "transcription": shown["transcription"],
        "turn_detection": shown["turn_detection"],
    }));
    assert_eq!(again.unwrap(), settings);
    assert!(!format!("{settings:?}").contains("Priya"));
}

#[test]
fn a_list_of_one_language_is_that_language() {
    let settings = asking(json!({ "model": "listen", "languages": ["gu"] })).unwrap();
    assert_eq!(settings.language.as_deref(), Some("gu"));

    for (language, languages) in [
        (json!(null), json!(["en", "hi"])),
        (json!("en"), json!(["en"])),
    ] {
        let asked = json!({ "model": "m", "language": language, "languages": languages });
        assert_eq!(fault(asking(asked)).1, LANGUAGES);
    }
}

#[test]
fn a_silence_the_client_names_is_used() {
    let with = |silence: Value| {
        read(json!({
            "transcription": { "model": "listen" },
            "turn_detection": { "type": "server_vad", "silence_duration_ms": silence },
        }))
    };
    let turns = with(json!(800)).unwrap().turns;
    assert_eq!(
        turns,
        Turns::Detected {
            silence_ms: Some(800),
            optional: false,
        }
    );
    for wrong in [json!(0), json!(10_001), json!(1.5), json!("500")] {
        assert_eq!(fault(with(wrong)).1, TURNS);
    }
}

#[test]
fn what_is_wrong_names_its_field() {
    let model = json!({ "model": "listen" });
    let cases = [
        (json!({}), "invalid_request", MODEL),
        (
            json!({ "transcription": { "model": 7 } }),
            "invalid_request",
            MODEL,
        ),
        (
            json!({ "transcription": { "model": "m", "keywords": "one" } }),
            "invalid_request",
            KEYWORDS,
        ),
        (
            json!({ "transcription": model, "format": { "type": "audio/pcmu" } }),
            "unsupported_format",
            FORMAT,
        ),
        (
            json!({ "transcription": model, "format": { "type": "audio/pcm", "rate": 44_100 } }),
            "unsupported_format",
            RATE,
        ),
        (
            json!({ "transcription": model, "turn_detection": { "type": "semantic_vad" } }),
            "invalid_request",
            TURNS,
        ),
    ];
    for (input, code, param) in cases {
        assert_eq!(fault(read(input)), (code.to_owned(), param.to_owned()));
    }
    let speaks = json!({ "type": "realtime", "audio": {} });
    assert_eq!(fault(Settings::read(Some(&speaks))).1, TYPE);
    assert_eq!(fault(Settings::read(None)).1, "session");
}
