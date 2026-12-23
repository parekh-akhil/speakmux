//! Audio formats, the credential wrapper, the provider context and the traits.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use reqwest::header::{HeaderMap, HeaderValue};
use speakmux_core::speech::{
    AudioFormat, AudioInput, Credential, ProviderContext, ProviderError, Speech, SttDetail,
    SttProvider, SttRequest, Transcript, TtsProvider, TtsRequest, Voice, http_client_from,
};

const NAMED: [(&str, AudioFormat, &str); 8] = [
    ("wav", AudioFormat::Wav, "audio/wav"),
    ("mp3", AudioFormat::Mp3, "audio/mpeg"),
    ("flac", AudioFormat::Flac, "audio/flac"),
    ("ogg", AudioFormat::Ogg, "audio/ogg"),
    ("opus", AudioFormat::Opus, "audio/opus"),
    ("webm", AudioFormat::Webm, "audio/webm"),
    ("m4a", AudioFormat::M4a, "audio/mp4"),
    (
        "pcm",
        AudioFormat::Pcm16 { sample_rate: 24000 },
        "audio/pcm",
    ),
];

#[test]
fn from_name_round_trips_with_extension() {
    for (name, format, _) in NAMED {
        assert_eq!(AudioFormat::from_name(name), Some(format), "{name}");
        assert_eq!(format.extension(), name);
    }
}

#[test]
fn mime_types_match_the_table() {
    for (name, format, mime) in NAMED {
        assert_eq!(format.mime(), mime, "{name}");
    }
}

#[test]
fn from_name_rejects_unknown_and_wrongly_cased_names() {
    assert_eq!(AudioFormat::from_name("aac"), None);
    assert_eq!(AudioFormat::from_name("WAV"), None);
    assert_eq!(AudioFormat::from_name(""), None);
    assert_eq!(AudioFormat::from_name(".wav"), None);
}

#[test]
fn manifest_names_are_the_one_table_of_format_names() {
    let table = [
        ("wav", AudioFormat::Wav),
        ("mp3", AudioFormat::Mp3),
        ("mpeg", AudioFormat::Mp3),
        ("mpga", AudioFormat::Mp3),
        ("m4a", AudioFormat::M4a),
        ("mp4", AudioFormat::M4a),
        ("flac", AudioFormat::Flac),
        ("ogg", AudioFormat::Ogg),
        ("opus", AudioFormat::Opus),
        ("webm", AudioFormat::Webm),
        ("pcm", AudioFormat::Pcm16 { sample_rate: 24000 }),
    ];
    for (name, format) in table {
        assert_eq!(
            AudioFormat::from_manifest_name(name),
            Some(format),
            "{name}"
        );
        assert!(format.manifest_names().contains(&name), "{name}");
    }
    let every: usize = AudioFormat::ALL
        .iter()
        .map(|format| format.manifest_names().len())
        .sum();
    assert_eq!(every, table.len());
    // A format's extension is always one of its manifest names.
    for (name, format, _) in NAMED {
        assert!(format.manifest_names().contains(&name), "{name}");
    }
    let pcm = AudioFormat::Pcm16 { sample_rate: 16000 };
    assert_eq!(pcm.manifest_names(), ["pcm"]);
}

#[test]
fn from_manifest_name_rejects_unknown_and_wrongly_cased_names() {
    for name in ["aac", "MP3", "Mpga", "", ".wav", "wave", "pcm16"] {
        assert_eq!(AudioFormat::from_manifest_name(name), None, "{name}");
    }
}

#[test]
fn media_types_and_their_common_aliases_name_a_format() {
    let wav = AudioFormat::Wav;
    for (media_type, format) in [
        ("audio/wav", wav),
        ("audio/x-wav", wav),
        ("audio/wave", wav),
        ("audio/vnd.wave", wav),
        ("audio/mpeg", AudioFormat::Mp3),
        ("audio/mp3", AudioFormat::Mp3),
        ("audio/mp4", AudioFormat::M4a),
        ("audio/x-m4a", AudioFormat::M4a),
        ("audio/m4a", AudioFormat::M4a),
        ("audio/ogg", AudioFormat::Ogg),
        ("audio/webm", AudioFormat::Webm),
        ("audio/flac", AudioFormat::Flac),
        ("audio/x-flac", AudioFormat::Flac),
        ("audio/opus", AudioFormat::Opus),
        ("Audio/X-WAV", wav),
    ] {
        assert_eq!(
            AudioFormat::from_media_type(media_type),
            Some(format),
            "{media_type}"
        );
    }
    for format in AudioFormat::ALL {
        assert_eq!(format.media_types()[0], format.mime());
        assert_eq!(AudioFormat::from_media_type(format.mime()), Some(format));
    }
    for unknown in ["audio/aac", "video/mp4", "audio/wav; codecs=1", "", "wav"] {
        assert_eq!(AudioFormat::from_media_type(unknown), None, "{unknown}");
    }
}

#[test]
fn pcm_keeps_its_own_sample_rate_in_the_extension() {
    let pcm = AudioFormat::Pcm16 { sample_rate: 16000 };
    assert_eq!(pcm.extension(), "pcm");
    assert_eq!(pcm.mime(), "audio/pcm");
}

#[test]
fn credential_debug_hides_the_secret() {
    let credential = Credential::new("secret-value".into());
    let shown = format!("{credential:?}");
    assert!(!shown.contains("secret-value"), "{shown}");
    assert_eq!(shown, "Credential(..)");
}

#[test]
fn credential_exposes_its_value_and_clones() {
    let credential = Credential::new("secret-value".into());
    assert_eq!(credential.expose(), "secret-value");
    assert_eq!(credential.clone().expose(), "secret-value");
}

#[test]
fn a_credential_is_stored_without_surrounding_whitespace() {
    assert_eq!(Credential::new("  key\n".into()).expose(), "key");
    assert_eq!(Credential::new("\tkey\r\n".into()).expose(), "key");
    assert_eq!(Credential::new("a b".into()).expose(), "a b");
    assert_eq!(Credential::new(" \n".into()).expose(), "");
}

#[test]
fn provider_context_debug_hides_the_secret_and_the_client() {
    let mut headers = HeaderMap::new();
    headers.insert("x-api-key", HeaderValue::from_static("header-secret"));
    let context = ProviderContext::new(
        http_client_from(reqwest::Client::builder().default_headers(headers)).unwrap(),
        Credential::new("secret-value".into()),
    );
    assert_eq!(context.credential.expose(), "secret-value");
    let shown = format!("{context:?}");
    assert_eq!(shown, "ProviderContext { credential: Credential(..), .. }");
    assert!(!format!("{:#?}", context.clone()).contains("secret"));
}

#[test]
fn audio_input_debug_shows_length_and_format_not_bytes() {
    let audio = AudioInput {
        bytes: Bytes::from_static(b"RIFFspoken-words"),
        format: AudioFormat::Wav,
    };
    assert_eq!(
        format!("{audio:?}"),
        "AudioInput { bytes: 16 bytes, format: Wav }"
    );
}

#[test]
fn speech_debug_shows_length_and_format_not_bytes() {
    let speech = Speech {
        provider_requests: Vec::new(),
        audio: Bytes::from_static(b"spoken-words"),
        format: AudioFormat::Pcm16 { sample_rate: 24000 },
        ignored: Vec::new(),
        tokens: None,
    };
    assert_eq!(
        format!("{speech:?}"),
        "Speech { audio: 12 bytes, format: Pcm16 { sample_rate: 24000 }, ignored: [], tokens: None, provider_requests: 0 }"
    );
}

#[test]
fn stt_request_debug_does_not_dump_the_audio() {
    let request = SttRequest {
        model: "model-a".into(),
        audio: AudioInput {
            bytes: Bytes::from_static(b"spoken-words"),
            format: AudioFormat::Flac,
        },
        language: Some("en".into()),
        prompt: None,
        detail: SttDetail::Text,
    };
    let shown = format!("{request:?}");
    assert!(!shown.contains("spoken-words"), "{shown}");
    assert!(shown.contains("12 bytes"), "{shown}");
    assert!(shown.contains("model-a"), "{shown}");
}

struct Fake;

#[async_trait]
impl SttProvider for Fake {
    async fn transcribe(&self, _request: SttRequest) -> Result<Transcript, ProviderError> {
        Ok(Transcript {
            provider_requests: Vec::new(),
            text: "hello".into(),
            language: None,
            duration_seconds: None,
            segments: Vec::new(),
            words: Vec::new(),
            confidence: None,
            tokens: None,
        })
    }
}

#[async_trait]
impl TtsProvider for Fake {
    async fn synthesize(&self, _request: TtsRequest) -> Result<Speech, ProviderError> {
        Ok(Speech {
            provider_requests: Vec::new(),
            audio: Bytes::new(),
            format: AudioFormat::Wav,
            ignored: Vec::new(),
            tokens: None,
        })
    }

    async fn voices(&self, _model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(Vec::new())
    }
}

/// What a user wrote is in no `Debug` output of a request, only its length.
#[test]
fn debug_of_a_request_gives_the_length_of_the_users_text() {
    let spoken = TtsRequest {
        model: "m".to_owned(),
        input: "zq-text".to_owned(),
        voice: "troy".to_owned(),
        language: None,
        format: AudioFormat::Wav,
        speed: None,
        instructions: Some("zq-manner".to_owned()),
    };
    let heard = SttRequest {
        model: "m".to_owned(),
        audio: AudioInput {
            bytes: Bytes::from_static(b"zq-audio"),
            format: AudioFormat::Wav,
        },
        language: None,
        prompt: Some("zq-prompt".to_owned()),
        detail: SttDetail::Text,
    };

    let (spoken, heard) = (format!("{spoken:?}"), format!("{heard:?}"));

    assert!(!spoken.contains("zq") && !heard.contains("zq"));
    assert!(spoken.contains("input: 7 bytes"), "{spoken}");
    assert!(spoken.contains("instructions: Some(9 bytes)"), "{spoken}");
    assert!(spoken.contains("voice: \"troy\""), "{spoken}");
    assert!(heard.contains("prompt: Some(9 bytes)"), "{heard}");
}

#[test]
fn both_traits_are_object_safe_and_shareable() {
    let stt: Arc<dyn SttProvider> = Arc::new(Fake);
    let tts: Arc<dyn TtsProvider> = Arc::new(Fake);
    fn is_send_sync<T: Send + Sync + ?Sized>(_: &T) {}
    is_send_sync(&*stt);
    is_send_sync(&*tts);
}
