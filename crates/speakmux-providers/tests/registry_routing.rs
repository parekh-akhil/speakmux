//! The registry's targets as the providers of a chain: a chain built from a
//! configuration calls the adapters the registry built, key by key.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use bytes::Bytes;
use serde_json::json;
use speakmux_core::config::load;
use speakmux_core::routing::chain::{Chain, ChainBuildError, build_all};
use speakmux_core::routing::target::TargetId;
use speakmux_core::routing::time::FixedJitter;
use speakmux_core::speech::{AudioFormat, AudioInput, SttDetail, SttRequest};
use speakmux_providers::registry::targets;
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// `text` with authentication off, which the default `listen` allows: the
/// gateway's own keys play no part here.
fn open(text: &str) -> String {
    format!("{text}\n[server.auth]\nenabled = false\n")
}

fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

fn stt_request() -> SttRequest {
    SttRequest {
        model: "the-model-of-the-request".into(),
        audio: AudioInput {
            bytes: Bytes::from_static(b"RIFF\x24\x00\x00\x00WAVEfmt "),
            format: AudioFormat::Wav,
        },
        language: None,
        prompt: None,
        detail: SttDetail::Text,
    }
}

fn id(provider: &str, credential: usize, model: &str) -> TargetId {
    TargetId {
        provider: provider.to_owned(),
        credential,
        model: model.to_owned(),
    }
}

#[tokio::test]
async fn a_chain_over_the_registrys_targets_calls_each_key_in_the_entrys_order() {
    let server = MockServer::start().await;
    for (key, heard) in [("Bearer zq-key-one", "one"), ("Bearer zq-key-two", "two")] {
        Mock::given(method("POST"))
            .and(path("/v1/audio/transcriptions"))
            .and(header("authorization", key))
            .and(body_string_contains("whisper-of-the-step"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "text": heard })))
            .mount(&server)
            .await;
    }
    let config = load(
        &open(&format!(
            "[providers.local]\nkind = \"openai_compatible\"\nbase_url = \"{}/v1\"\n\
             credentials = [\"env:KEY_ONE\", \"env:KEY_TWO\"]\nstrategy = \"round_robin\"\n\
             [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\
             [[chains.listen.steps]]\ntargets = [\"local/whisper-of-the-step\"]\n",
            server.uri()
        )),
        "config.toml",
    )
    .unwrap();
    let env = env(&[("KEY_ONE", "zq-key-one"), ("KEY_TWO", "zq-key-two")]);
    let providers = targets(&config, &env).unwrap().providers();

    let chain = Chain::from_config(&config, "listen", &providers).unwrap();

    let model = "whisper-of-the-step";
    assert_eq!(
        chain.targets(),
        [vec![id("local", 0, model), id("local", 1, model)]]
    );
    // The entry's round robin: the first request starts at the first key,
    // the second at the second.
    let mut answers = Vec::new();
    for _ in 0..3 {
        let routed = chain
            .transcribe(stt_request(), &FixedJitter(1.0))
            .await
            .unwrap();
        assert_eq!(routed.attempts.len(), 1);
        answers.push((routed.value.text, routed.target.to_string()));
    }
    let expected = [
        ("one", "local/whisper-of-the-step"),
        ("two", "local/whisper-of-the-step#2"),
        ("one", "local/whisper-of-the-step"),
    ]
    .map(|(heard, target)| (heard.to_owned(), target.to_owned()));
    assert_eq!(answers, expected);
    let debug = format!("{providers:?} {chain:?}");
    assert!(debug.contains("local"), "{debug}");
    assert!(!debug.contains("zq-key"), "{debug}");
}

#[test]
fn the_providers_hold_every_entry_and_nothing_else() {
    let config = load(
        &open(
            "[providers.groq]\ncredentials = [\"env:GROQ_KEY\"]\n\
         [chains.speak]\nkind = \"tts\"\ndeadline_ms = 1000\n\
         [[chains.speak.steps]]\ntargets = [\"groq/a-voice-model\"]\n",
        ),
        "config.toml",
    )
    .unwrap();
    let providers = targets(&config, &env(&[("GROQ_KEY", "zq-key")]))
        .unwrap()
        .providers();

    let chains = build_all(&config, &providers).unwrap();
    assert_eq!(chains.len(), 1);
    assert_eq!(
        chains["speak"].targets(),
        [vec![id("groq", 0, "a-voice-model")]]
    );

    let mut other = config.clone();
    if let Some(chain) = other.chains.get_mut("speak") {
        chain.steps[0].targets[0].provider = "deepgram".to_owned();
    }
    assert_eq!(
        build_all(&other, &providers).unwrap_err(),
        [ChainBuildError::NoProvider {
            chain: "speak".to_owned(),
            provider: "deepgram".to_owned()
        }]
    );
}
