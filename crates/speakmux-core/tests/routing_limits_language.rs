//! The language of a request checked against the languages a model lists,
//! before the model is called, and where the check stands among the others.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use bytes::Bytes;
use speakmux_core::config::{ChunkingConfig, LanguageConfig};
use speakmux_core::manifest;
use speakmux_core::routing::limits::{self, Limits, check_stt};
use speakmux_core::speech::{
    AudioFormat, AudioInput, ErrorKind, ProviderError, SttDetail, SttRequest, TtsRequest, Voice,
};

const ON: ChunkingConfig = ChunkingConfig {
    enabled: true,
    max_pieces: 32,
};

/// A language that is written nowhere a message may show it.
const MARKER: &str = "zq-secret-marker";

fn listing(codes: &[&str]) -> Limits {
    Limits {
        languages: codes.iter().map(|code| (*code).to_owned()).collect(),
        ..Limits::default()
    }
}

fn enforcing() -> LanguageConfig {
    LanguageConfig::default()
}

fn not_enforcing() -> LanguageConfig {
    LanguageConfig {
        enforce: false,
        scripts: BTreeMap::new(),
        ..LanguageConfig::default()
    }
}

fn stt(language: Option<&str>) -> SttRequest {
    SttRequest {
        model: "m".to_owned(),
        audio: AudioInput {
            bytes: Bytes::from_static(b"RIFF"),
            format: AudioFormat::Wav,
        },
        language: language.map(str::to_owned),
        prompt: None,
        detail: SttDetail::Text,
    }
}

fn tts(input: &str, language: Option<&str>) -> TtsRequest {
    TtsRequest {
        model: "m".to_owned(),
        input: input.to_owned(),
        voice: "troy".to_owned(),
        language: language.map(str::to_owned),
        format: AudioFormat::Wav,
        speed: None,
        instructions: None,
    }
}

/// The check with the voice of the request as the voice of the target.
fn check_tts(
    limits: &Limits,
    request: &TtsRequest,
    voices: Option<&[Voice]>,
    chunking: &ChunkingConfig,
    language: &LanguageConfig,
) -> Result<(), ProviderError> {
    let voice = Some(request.voice.as_str());
    limits::check_tts(limits, request, voice, voices, chunking, language).map(drop)
}

fn speak(
    limits: &Limits,
    language: Option<&str>,
    config: &LanguageConfig,
) -> Result<(), ProviderError> {
    check_tts(limits, &tts("Hi.", language), None, &ON, config)
}

fn transcribe(
    limits: &Limits,
    language: Option<&str>,
    config: &LanguageConfig,
) -> Result<(), ProviderError> {
    check_stt(limits, &stt(language), config)
}

fn voice(id: &str) -> Voice {
    Voice {
        id: id.to_owned(),
        name: id.to_owned(),
        languages: Vec::new(),
    }
}

fn refused(result: Result<(), ProviderError>) -> ProviderError {
    let error = result.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::UnsupportedLanguage, "{error}");
    assert_eq!(error.code(), "unsupported_language");
    assert_eq!(error.status(), None);
    assert!(error.refusal().is_some());
    error
}

#[test]
fn a_language_the_model_lists_passes() {
    let limits = listing(&["en", "hi"]);
    for language in ["en", "hi", "EN", "Hi"] {
        assert!(
            speak(&limits, Some(language), &enforcing()).is_ok(),
            "{language}"
        );
        assert!(
            transcribe(&limits, Some(language), &enforcing()).is_ok(),
            "{language}"
        );
    }
}

#[test]
fn a_language_the_model_does_not_list_is_refused() {
    let limits = listing(&["en"]);
    let spoken = refused(speak(&limits, Some("hi"), &enforcing()));
    let heard = refused(transcribe(&limits, Some("hi"), &enforcing()));
    assert_eq!(spoken.message(), heard.message());
}

/// The first parts are compared, whichever side has more.
#[test]
fn a_region_is_not_part_of_the_comparison() {
    for (asked, listed) in [
        ("hi-IN", "hi"),
        ("hi", "hi-IN"),
        ("hi-IN", "hi-US"),
        ("HI-in", "hi"),
    ] {
        let limits = listing(&[listed]);
        assert!(
            speak(&limits, Some(asked), &enforcing()).is_ok(),
            "{asked} {listed}"
        );
        assert!(
            transcribe(&limits, Some(asked), &enforcing()).is_ok(),
            "{asked} {listed}"
        );
    }
    refused(speak(&listing(&["hi-IN"]), Some("gu-IN"), &enforcing()));
    refused(speak(&listing(&["en", "hi"]), Some("h"), &enforcing()));
}

#[test]
fn any_listed_language_is_enough() {
    let limits = listing(&["en", "hi", "gu"]);
    assert!(speak(&limits, Some("gu"), &enforcing()).is_ok());
    refused(speak(&limits, Some("ar"), &enforcing()));
}

#[test]
fn a_model_without_a_list_is_not_checked() {
    let none = Limits::default();
    assert!(speak(&none, Some("hi"), &enforcing()).is_ok());
    assert!(transcribe(&none, Some("hi"), &enforcing()).is_ok());
    assert!(speak(&listing(&[]), Some("anything at all"), &enforcing()).is_ok());
}

#[test]
fn a_request_without_a_language_is_not_checked() {
    let limits = listing(&["en"]);
    assert!(speak(&limits, None, &enforcing()).is_ok());
    assert!(transcribe(&limits, None, &enforcing()).is_ok());
    // An empty language counts as not sent.
    assert!(speak(&limits, Some(""), &enforcing()).is_ok());
    assert!(transcribe(&limits, Some(""), &enforcing()).is_ok());
}

#[test]
fn enforce_off_checks_nothing() {
    let limits = listing(&["en"]);
    assert!(speak(&limits, Some("hi"), &not_enforcing()).is_ok());
    assert!(transcribe(&limits, Some("hi"), &not_enforcing()).is_ok());
}

/// The message is fixed: it says what the check is and repeats neither the
/// language nor the text.
#[test]
fn the_message_repeats_nothing_of_the_request() {
    let limits = listing(&["en"]);
    let request = tts(MARKER, Some(MARKER));
    let spoken = refused(check_tts(&limits, &request, None, &ON, &enforcing()));
    let heard = refused(check_stt(&limits, &stt(Some(MARKER)), &enforcing()));
    let other = refused(speak(&limits, Some("xq"), &enforcing()));
    for message in [spoken.message(), heard.message(), other.message()] {
        assert!(!message.contains(MARKER), "{message}");
        assert!(!message.contains("xq"), "{message}");
        assert!(message.contains("`languages`"), "{message}");
    }
    assert_eq!(spoken.message(), other.message());
    assert_eq!(spoken.message(), heard.message());
}

/// For speech: empty text, speech format, language, voice, length.
#[test]
fn for_speech_the_language_comes_after_the_format_and_before_the_voice_and_length() {
    let wrong = Some("hi");
    let voices = [voice("autumn")];
    let limits = Limits {
        max_chars: Some(3),
        output_formats: vec!["mp3".to_owned()],
        ..listing(&["en"])
    };
    let mp3 = |input: &str| TtsRequest {
        format: AudioFormat::Mp3,
        ..tts(input, wrong)
    };

    // Over the length and an unknown voice, and the language is wrong: the
    // language is named.
    refused(check_tts(
        &limits,
        &mp3("long text"),
        Some(&voices),
        &ON,
        &enforcing(),
    ));
    // The right language leaves the voice, then the length.
    let right = TtsRequest {
        language: Some("en".to_owned()),
        ..mp3("long text")
    };
    let error = check_tts(&limits, &right, Some(&voices), &ON, &enforcing()).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::UnsupportedCapability);
    let known = TtsRequest {
        voice: "autumn".to_owned(),
        ..right
    };
    let error = check_tts(&limits, &known, Some(&voices), &ON, &enforcing()).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InputTooLarge);

    // The format comes first.
    let wav = tts("long text", wrong);
    let error = check_tts(&limits, &wav, Some(&voices), &ON, &enforcing()).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::UnsupportedFormat);
    // And empty text before it.
    let empty = tts("  ", wrong);
    let error = check_tts(&limits, &empty, Some(&voices), &ON, &enforcing()).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidRequest);
}

/// With the check off, the voice and the length speak as before.
#[test]
fn enforce_off_leaves_the_other_checks_as_they_were() {
    let voices = [voice("autumn")];
    let limits = listing(&["en"]);
    let error = check_tts(
        &limits,
        &tts("Hi.", Some("hi")),
        Some(&voices),
        &ON,
        &not_enforcing(),
    )
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::UnsupportedCapability);
}

/// For transcription the language comes first, before the format.
#[test]
fn for_transcription_the_language_comes_first() {
    let limits = Limits {
        input_formats: vec!["mp3".to_owned()],
        max_bytes: Some(1),
        ..listing(&["en"])
    };
    refused(check_stt(&limits, &stt(Some("hi")), &enforcing()));
    let error = check_stt(&limits, &stt(Some("en")), &enforcing()).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::UnsupportedFormat);
}

#[test]
fn the_languages_of_a_manifest_model_become_the_languages_of_its_limits() {
    let text = std::fs::read_to_string(format!(
        "{}/tests/fixtures/valid.toml",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let parsed = manifest::parse(&text).unwrap();
    let languages: Vec<_> = parsed
        .models
        .iter()
        .map(|model| Limits::from(model).languages)
        .collect();
    assert_eq!(languages[0], ["en", "hi", "gu"]);
    assert_eq!(languages[1], ["en"]);
    assert_eq!(Limits::default().languages, Vec::<String>::new());
}
