//! The providers the registry builds carry each model's limits from its
//! kind's manifest, and their voice lists, so a chain refuses a request a
//! target cannot take before anything is sent.
//!
//! No test reaches the network: a request is refused, or goes to a server
//! on the loopback address.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use bytes::Bytes;
use serde_json::json;
use speakmux_core::config::{ChainKind, load};
use speakmux_core::routing::chain::{Chain, build_direct};
use speakmux_core::routing::time::FixedJitter;
use speakmux_core::routing::trace::Attempt;
use speakmux_core::speech::{AudioFormat, AudioInput, SttDetail, SttRequest, TtsRequest};
use speakmux_providers::registry::{direct_models, targets};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const FULL: FixedJitter = FixedJitter(1.0);

const ENGLISH: &str = "canopylabs/orpheus-v1-english";

/// A `groq` entry that serves one Whisper model directly, and chains that
/// name the other one too.
const TEXT: &str = r#"
[providers.groq]
credentials = ["env:K1"]
stt_models = ["whisper-large-v3"]
tts_models = ["canopylabs/orpheus-v1-english"]

[server.auth]
enabled = false

[chains.listen]
kind = "stt"
deadline_ms = 1000

[[chains.listen.steps]]
targets = ["groq/whisper-large-v3-turbo", "groq/whisper-large-v3"]

[chains.speak]
kind = "tts"
deadline_ms = 1000

[[chains.speak.steps]]
targets = ["groq/canopylabs/orpheus-v1-english"]
"#;

fn env() -> BTreeMap<String, String> {
    BTreeMap::from([("K1".to_owned(), "zq-key".to_owned())])
}

fn outcomes(attempts: &[Attempt]) -> Vec<(String, &'static str)> {
    let outcome = |attempt: &Attempt| {
        let code = attempt.outcome.err().unwrap_or("ok");
        (attempt.target.to_string(), code)
    };
    attempts.iter().map(outcome).collect()
}

/// A clip one byte over Groq's 25 MB upload limit. MP3 is not decoded, so
/// only its size counts.
fn oversized() -> SttRequest {
    SttRequest {
        model: "the-model-of-the-request".to_owned(),
        audio: AudioInput {
            bytes: Bytes::from(vec![0; 25_000_001]),
            format: AudioFormat::Mp3,
        },
        language: None,
        prompt: None,
        detail: SttDetail::Text,
    }
}

fn speech(voice: &str, format: AudioFormat) -> TtsRequest {
    TtsRequest {
        model: "the-model-of-the-request".to_owned(),
        input: "What is the weather in Mumbai today?".to_owned(),
        voice: voice.to_owned(),
        language: None,
        format,
        speed: None,
        instructions: None,
    }
}

/// A configured chain gets the manifest's limits for each model it names,
/// also for one the entry's `stt_models` leaves out. A clip over Groq's
/// upload limit ends with `input_too_large`: no call was made, and no retry
/// could help.
#[tokio::test]
async fn a_configured_chain_has_the_manifests_limits() {
    let config = load(TEXT, "config.toml").unwrap();
    let providers = targets(&config, &env()).unwrap().providers();
    let chain = Chain::from_config(&config, "listen", &providers).unwrap();

    let error = chain.transcribe(oversized(), &FULL).await.unwrap_err();

    assert_eq!(error.code(), "input_too_large");
    assert_eq!(
        outcomes(error.attempts()),
        [
            ("groq/whisper-large-v3-turbo".to_owned(), "input_too_large"),
            ("groq/whisper-large-v3".to_owned(), "input_too_large"),
        ]
    );
}

/// The voices of Groq's English model are its own six: an Arabic voice is
/// refused for it, in a configured chain and in the direct chain. A format
/// Groq does not produce is refused too.
#[tokio::test]
async fn groqs_voices_and_formats_are_checked() {
    let config = load(TEXT, "config.toml").unwrap();
    let listed = direct_models(&config).unwrap();
    let providers = targets(&config, &env())
        .unwrap()
        .providers()
        .load_voices(&config, &listed)
        .await;
    let configured = Chain::from_config(&config, "speak", &providers).unwrap();
    let direct = build_direct(&config, &providers, &listed).unwrap();
    let english = direct[&format!("groq/{ENGLISH}")]
        .get(ChainKind::Tts)
        .unwrap();

    for chain in [&configured, english] {
        let error = chain
            .synthesize(speech("fahad", AudioFormat::Wav), &FULL)
            .await
            .unwrap_err();
        assert_eq!(
            outcomes(error.attempts()),
            [(format!("groq/{ENGLISH}"), "unsupported_capability")]
        );
        let error = chain
            .synthesize(speech("troy", AudioFormat::Mp3), &FULL)
            .await
            .unwrap_err();
        assert_eq!(
            outcomes(error.attempts()),
            [(format!("groq/{ENGLISH}"), "unsupported_format")]
        );
    }
}

/// An `openai_compatible` model has no limits: neither a clip over Groq's
/// upload limit in a format Groq refuses, nor long text, is refused before
/// the call, and the text is sent whole.
#[tokio::test]
async fn an_openai_compatible_target_is_never_refused_by_the_limits() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/audio/transcriptions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "text": "heard" })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/audio/speech"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"ID3-audio".to_vec()))
        .expect(1)
        .mount(&server)
        .await;
    let text = format!(
        "[providers.local]\nkind = \"openai_compatible\"\nbase_url = \"{}/v1\"\n\
         credentials = [\"env:K1\"]\nstt_models = [\"m\"]\ntts_models = [\"v\"]\n\
         [server.auth]\nenabled = false\n",
        server.uri()
    );
    let config = load(&text, "config.toml").unwrap();
    let listed = direct_models(&config).unwrap();
    let providers = targets(&config, &env()).unwrap().providers();
    let direct = build_direct(&config, &providers, &listed).unwrap();
    let listen = direct["local/m"].get(ChainKind::Stt).unwrap();
    let speak = direct["local/v"].get(ChainKind::Tts).unwrap();

    let clip = SttRequest {
        audio: AudioInput {
            format: AudioFormat::Opus,
            ..oversized().audio
        },
        ..oversized()
    };
    let heard = listen.transcribe(clip, &FULL).await.unwrap();
    let long = TtsRequest {
        input: "Speak this sentence. ".repeat(2_000),
        ..speech("any-voice", AudioFormat::Mp3)
    };
    let spoken = speak.synthesize(long, &FULL).await.unwrap();

    assert_eq!(outcomes(&heard.attempts), [("local/m".to_owned(), "ok")]);
    assert_eq!(outcomes(&spoken.attempts), [("local/v".to_owned(), "ok")]);
}
