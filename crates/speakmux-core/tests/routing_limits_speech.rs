//! The limits of a target checked against a speech request before the
//! target is called: formats, voices, `max_chars` and the pieces a text is
//! spoken in.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::config::{ChunkingConfig, LanguageConfig};
use speakmux_core::routing::limits::{self, Limits, Spoken, spoken};
use speakmux_core::speech::{AudioFormat, ErrorKind, ProviderError, TtsRequest, Voice};

/// `[chunking]` as by default: on, at most 32 pieces.
const ON: ChunkingConfig = ChunkingConfig {
    enabled: true,
    max_pieces: 32,
};

/// `[chunking]` off.
const OFF: ChunkingConfig = ChunkingConfig {
    enabled: false,
    max_pieces: 32,
};

/// `[chunking]` on, at most `max_pieces` pieces.
fn at(max_pieces: u32) -> ChunkingConfig {
    ChunkingConfig {
        enabled: true,
        max_pieces,
    }
}

fn check_tts(
    limits: &Limits,
    request: &TtsRequest,
    voices: Option<&[Voice]>,
    chunking: &ChunkingConfig,
) -> Result<(), ProviderError> {
    limits::check_tts(
        limits,
        request,
        Some(&request.voice),
        voices,
        chunking,
        &LanguageConfig::default(),
    )
    .map(drop)
}

/// Text a request may hold. No refusal may repeat it.
const MARKER: &str = "zq-secret-marker";

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

fn tts(input: &str, voice: &str, format: AudioFormat) -> TtsRequest {
    TtsRequest {
        model: MARKER.to_owned(),
        input: input.to_owned(),
        voice: voice.to_owned(),
        language: None,
        format,
        speed: None,
        instructions: None,
    }
}

fn voice(id: &str) -> Voice {
    Voice {
        id: id.to_owned(),
        name: id.to_owned(),
        languages: Vec::new(),
    }
}

/// Checks that `result` is a refusal of `kind` whose message names `limit`
/// and repeats nothing of the request.
fn refused(result: Result<(), ProviderError>, kind: ErrorKind, limit: &str) -> String {
    let error = result.unwrap_err();
    assert_eq!(error.kind(), kind, "{error}");
    let message = error.to_string();
    assert!(message.contains(limit), "{message}");
    assert!(!message.contains(MARKER), "{message}");
    assert_eq!(error.status(), None);
    message
}

#[test]
fn output_formats_by_their_manifest_names() {
    let only_wav = Limits {
        output_formats: names(&["wav"]),
        ..Limits::default()
    };
    assert!(check_tts(&only_wav, &tts("Hi.", MARKER, AudioFormat::Wav), None, &ON).is_ok());
    refused(
        check_tts(&only_wav, &tts("Hi.", MARKER, AudioFormat::Mp3), None, &ON),
        ErrorKind::UnsupportedFormat,
        "`output_formats`",
    );
    let pcm = Limits {
        output_formats: names(&["pcm"]),
        ..Limits::default()
    };
    let raw = AudioFormat::Pcm16 {
        sample_rate: 16_000,
    };
    assert!(check_tts(&pcm, &tts("Hi.", MARKER, raw), None, &ON).is_ok());
}

#[test]
fn a_voice_the_target_does_not_list_is_refused() {
    let none = Limits::default();
    let listed = [voice("troy"), voice("autumn")];
    let request = |voice: &str| tts("Hi.", voice, AudioFormat::Wav);

    assert!(check_tts(&none, &request("troy"), Some(&listed), &ON).is_ok());
    refused(
        check_tts(&none, &request(MARKER), Some(&listed), &ON),
        ErrorKind::UnsupportedCapability,
        "voice",
    );
    // No list, or an empty one, is not checked.
    assert!(check_tts(&none, &request(MARKER), None, &ON).is_ok());
    assert!(check_tts(&none, &request(MARKER), Some(&[]), &ON).is_ok());
}

/// `max_chars` counts characters, not bytes.
#[test]
fn max_chars_counts_characters() {
    let limits = Limits {
        max_chars: Some(5),
        ..Limits::default()
    };
    let five = "नमस्ते".chars().take(5).collect::<String>();
    assert_eq!(five.chars().count(), 5);
    assert!(five.len() > 5);

    assert!(check_tts(&limits, &tts(&five, MARKER, AudioFormat::Mp3), None, &OFF).is_ok());
    let message = refused(
        check_tts(
            &limits,
            &tts("abcdef", MARKER, AudioFormat::Mp3),
            None,
            &OFF,
        ),
        ErrorKind::InputTooLarge,
        "`max_chars`",
    );
    assert!(message.contains("chunking"), "{message}");
}

/// Over `max_chars` with chunking on, text is passed on when its speech can
/// be joined from pieces, and refused otherwise.
#[test]
fn max_chars_with_chunking_on() {
    let limits = Limits {
        max_chars: Some(5),
        ..Limits::default()
    };
    let text = format!("Long text. {MARKER}");
    let raw = AudioFormat::Pcm16 {
        sample_rate: 24_000,
    };

    for joinable in [AudioFormat::Wav, raw] {
        let request = tts(&text, MARKER, joinable);
        assert!(
            check_tts(&limits, &request, None, &ON).is_ok(),
            "{joinable:?}"
        );
        refused(
            check_tts(&limits, &request, None, &OFF),
            ErrorKind::InputTooLarge,
            "`max_chars`",
        );
    }
    for format in [AudioFormat::Mp3, AudioFormat::Opus, AudioFormat::Flac] {
        let message = refused(
            check_tts(&limits, &tts(&text, MARKER, format), None, &ON),
            ErrorKind::InputTooLarge,
            "`max_chars`",
        );
        assert!(message.contains("joined"), "{message}");
    }
}

/// One rule says whether a target speaks a text whole or in pieces: within
/// the limit whole, over it in the pieces `split` gives, and refused when
/// it would need more than `max_pieces`, at its fewest or as split.
#[test]
fn spoken_says_whole_or_in_pieces_and_counts_the_pieces() {
    let limits = Limits {
        max_chars: Some(10),
        ..Limits::default()
    };
    let three = tts("Aaaa bbbb. Cccc dddd. Eeee ffff.", MARKER, AudioFormat::Wav);

    assert_eq!(
        spoken(&limits, &tts("Aaaa bbbb.", MARKER, AudioFormat::Wav), &ON).unwrap(),
        Spoken::Whole
    );
    assert_eq!(
        spoken(&Limits::default(), &three, &ON).unwrap(),
        Spoken::Whole
    );
    assert_eq!(
        spoken(&limits, &three, &at(3)).unwrap(),
        Spoken::InPieces(vec!["Aaaa bbbb.", "Cccc dddd.", "Eeee ffff."])
    );
    // One or two pieces of 10 cannot hold the 27 characters that are not
    // spaces, so the text is refused without a split.
    for max_pieces in [1, 2] {
        let message = refused(
            spoken(&limits, &three, &at(max_pieces)).map(drop),
            ErrorKind::InputTooLarge,
            "`max_pieces`",
        );
        assert!(message.contains("[chunking]"), "{message}");
        refused(
            check_tts(&limits, &three, None, &at(max_pieces)),
            ErrorKind::InputTooLarge,
            "`max_pieces`",
        );
    }
    // Two pieces of 10 could hold the 12 characters that are not spaces,
    // but `split` keeps each sentence whole and needs three.
    let short = tts("Aa b. Cc d. Ee f.", MARKER, AudioFormat::Wav);
    refused(
        spoken(&limits, &short, &at(2)).map(drop),
        ErrorKind::InputTooLarge,
        "`max_pieces`",
    );
    assert_eq!(
        spoken(&limits, &short, &at(3)).unwrap(),
        Spoken::InPieces(vec!["Aa b.", "Cc d.", "Ee f."])
    );
}
