//! The limits of a target checked against a request before the target is
//! called: each limit refused just over its edge and accepted at it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod speech_wav_common;

use std::time::Duration;

use bytes::Bytes;
use speakmux_core::config::{ChunkingConfig, LanguageConfig};
use speakmux_core::routing::limits::{self, Limits, Spoken, spoken};
use speakmux_core::speech::{
    AudioFormat, AudioInput, ErrorKind, ProviderError, SttDetail, SttRequest, TtsRequest, Voice,
    wav_duration,
};
use speech_wav_common::{GROQ_WAV, MONO_16, seconds, wav};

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

fn check_stt(limits: &Limits, request: &SttRequest) -> Result<(), ProviderError> {
    limits::check_stt(limits, request, &LanguageConfig::default())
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

fn stt(bytes: Vec<u8>, format: AudioFormat) -> SttRequest {
    SttRequest {
        model: MARKER.to_owned(),
        audio: AudioInput {
            bytes: Bytes::from(bytes),
            format,
        },
        language: None,
        prompt: Some(MARKER.to_owned()),
        detail: SttDetail::Text,
    }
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
fn no_limits_accept_anything() {
    let none = Limits::default();

    assert!(check_stt(&none, &stt(b"RIFF".to_vec(), AudioFormat::Wav)).is_ok());
    assert!(check_stt(&none, &stt(vec![7; 10_000], AudioFormat::Opus)).is_ok());
    let long = "word ".repeat(1_000);
    let request = tts(&long, MARKER, AudioFormat::Mp3);
    assert!(check_tts(&none, &request, None, &OFF).is_ok());
}

#[test]
fn max_bytes_is_the_length_of_the_audio() {
    let limits = Limits {
        max_bytes: Some(100),
        ..Limits::default()
    };

    assert!(check_stt(&limits, &stt(vec![1; 100], AudioFormat::Mp3)).is_ok());
    refused(
        check_stt(&limits, &stt(vec![1; 101], AudioFormat::Mp3)),
        ErrorKind::InputTooLarge,
        "`max_bytes`",
    );
}

#[test]
fn input_formats_by_their_manifest_names() {
    let only_wav = Limits {
        input_formats: names(&["wav"]),
        ..Limits::default()
    };
    assert!(check_stt(&only_wav, &stt(wav(&MONO_16, &[], false), AudioFormat::Wav)).is_ok());
    refused(
        check_stt(&only_wav, &stt(vec![1; 4], AudioFormat::Mp3)),
        ErrorKind::UnsupportedFormat,
        "`input_formats`",
    );

    // MP3 has three names, and MPEG-4 audio two.
    for name in ["mp3", "mpeg", "mpga"] {
        let limits = Limits {
            input_formats: names(&[name]),
            ..Limits::default()
        };
        assert!(
            check_stt(&limits, &stt(vec![1; 4], AudioFormat::Mp3)).is_ok(),
            "{name}"
        );
    }
    for name in ["m4a", "mp4"] {
        let limits = Limits {
            input_formats: names(&[name]),
            ..Limits::default()
        };
        assert!(
            check_stt(&limits, &stt(vec![1; 4], AudioFormat::M4a)).is_ok(),
            "{name}"
        );
    }
}

/// The list of Groq's Whisper models: every format with a name in it is
/// accepted, and Opus and raw PCM, which it does not name, are refused.
#[test]
fn groqs_input_formats() {
    let whisper = Limits {
        input_formats: names(&[
            "flac", "mp3", "mp4", "mpeg", "mpga", "m4a", "ogg", "wav", "webm",
        ]),
        ..Limits::default()
    };
    for format in AudioFormat::ALL {
        let result = check_stt(&whisper, &stt(vec![1; 4], format));
        match format {
            AudioFormat::Opus | AudioFormat::Pcm16 { .. } => {
                refused(result, ErrorKind::UnsupportedFormat, "`input_formats`");
            }
            _ => assert!(result.is_ok(), "{format:?}"),
        }
    }
}

#[test]
fn max_clip_seconds_reads_the_length_of_a_wav_clip() {
    let limits = Limits {
        max_clip_seconds: Some(2),
        ..Limits::default()
    };
    let two = wav(&MONO_16, &seconds(2), false);
    assert_eq!(wav_duration(&two), Some(Duration::from_secs(2)));
    assert!(check_stt(&limits, &stt(two, AudioFormat::Wav)).is_ok());

    // One frame more than two seconds.
    let mut samples = seconds(2);
    samples.extend_from_slice(&[0, 0]);
    let over = wav(&MONO_16, &samples, false);
    refused(
        check_stt(&limits, &stt(over, AudioFormat::Wav)),
        ErrorKind::InputTooLarge,
        "`max_clip_seconds`",
    );
}

/// A streamed WAV gives `0xFFFFFFFF` as its lengths, as Groq's does; its
/// length is still read.
#[test]
fn max_clip_seconds_reads_a_streamed_header() {
    let streamed = wav(&MONO_16, &seconds(3), true);
    let at = |limit| Limits {
        max_clip_seconds: Some(limit),
        ..Limits::default()
    };
    assert!(check_stt(&at(3), &stt(streamed.clone(), AudioFormat::Wav)).is_ok());
    refused(
        check_stt(&at(2), &stt(streamed, AudioFormat::Wav)),
        ErrorKind::InputTooLarge,
        "`max_clip_seconds`",
    );

    let length = wav_duration(GROQ_WAV).unwrap();
    let whole = u32::try_from(length.as_secs()).unwrap();
    assert!(length > Duration::from_secs(u64::from(whole)));
    let groq = || stt(GROQ_WAV.to_vec(), AudioFormat::Wav);
    assert!(check_stt(&at(whole + 1), &groq()).is_ok());
    refused(
        check_stt(&at(whole), &groq()),
        ErrorKind::InputTooLarge,
        "`max_clip_seconds`",
    );
}

#[test]
fn a_wav_clip_whose_length_cannot_be_read_is_refused() {
    let limits = Limits {
        max_clip_seconds: Some(600),
        ..Limits::default()
    };

    let message = refused(
        check_stt(&limits, &stt(b"RIFF".to_vec(), AudioFormat::Wav)),
        ErrorKind::UnsupportedFormat,
        "`max_clip_seconds`",
    );
    assert!(message.contains("could not be read"), "{message}");
    // Without the limit, the length is not read at all.
    let none = Limits::default();
    assert!(check_stt(&none, &stt(b"RIFF".to_vec(), AudioFormat::Wav)).is_ok());
}

/// Only WAV is measured: a clip of another format is not decoded, whatever
/// its bytes.
#[test]
fn other_formats_are_not_decoded() {
    let limits = Limits {
        max_clip_seconds: Some(1),
        ..Limits::default()
    };
    let long_wav = wav(&MONO_16, &seconds(5), false);
    for format in AudioFormat::ALL {
        if format == AudioFormat::Wav {
            continue;
        }
        assert!(
            check_stt(&limits, &stt(long_wav.clone(), format)).is_ok(),
            "{format:?}"
        );
        assert!(
            check_stt(&limits, &stt(vec![0xff; 64], format)).is_ok(),
            "{format:?}"
        );
    }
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
    let at = |max_pieces| ChunkingConfig {
        enabled: true,
        max_pieces,
    };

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
