//! The limits of a target checked against a request before the target is
//! called: the size, format and length of the audio of a transcription, each
//! refused just over its edge and accepted at it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod speech_wav_common;

use std::time::Duration;

use bytes::Bytes;
use speakmux_core::config::{ChunkingConfig, LanguageConfig};
use speakmux_core::manifest::Model;
use speakmux_core::routing::limits::{self, Limits};
use speakmux_core::speech::{
    AudioFormat, AudioInput, ErrorKind, LiveRequest, ProviderError, SttDetail, SttRequest,
    TtsRequest, Turns, Voice, wav_duration,
};
use speech_wav_common::{GROQ_WAV, MONO_16, seconds, wav};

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

/// The limits of a manifest model that marks `capability` unsupported.
fn without(capability: &str) -> Limits {
    let model = format!(
        "id = \"m\"\nkind = \"stt\"\ngroup = \"free\"\n[capabilities]\n\
         {capability} = {{ status = \"unsupported\", note = \"A test.\" }}\n"
    );
    Limits::from(&toml::from_str::<Model>(&model).unwrap())
}

#[test]
fn a_model_is_asked_only_for_what_its_manifest_does_not_rule_out() {
    let clip = stt(vec![1; 100], AudioFormat::Mp3);
    let session = LiveRequest {
        model: MARKER.to_owned(),
        language: None,
        prompt: Some(MARKER.to_owned()),
        sample_rate: 16_000,
        turns: Turns::Committed,
    };
    let check_live =
        |limits: &Limits| limits::check_live(limits, &session, &LanguageConfig::default());

    let live_only = without("sync");
    refused(
        check_stt(&live_only, &clip),
        ErrorKind::UnsupportedCapability,
        "live audio only",
    );
    assert!(check_live(&live_only).is_ok());

    let clips_only = without("live");
    refused(
        check_live(&clips_only),
        ErrorKind::UnsupportedCapability,
        "clips only",
    );
    assert!(check_stt(&clips_only, &clip).is_ok());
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
