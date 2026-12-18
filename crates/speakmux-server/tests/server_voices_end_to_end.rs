//! Voices and languages through the whole gateway: a `groq` entry with
//! Groq's own models, voices and languages, whose adapter talks to a local
//! server that gives Groq's recorded speech. A client names one alias and one
//! chain; the script of the text chooses the chain, the model and the voice.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;
mod server_speech;

use std::sync::Arc;

use reqwest::Url;
use serde_json::{Value, json};
use server_common::{KEY_VARIABLE, Running, env, error_answer};
use server_replay::header;
use server_speech::{recorded_audio, say, speaking, spoken};
use speakmux_core::config::Strategy;
use speakmux_core::routing::chain::{Provider, Providers};
use speakmux_core::speech::{Credential, ProviderContext, http_client};
use speakmux_providers::groq;
use speakmux_server::{ConfigFile, app, check};
use wiremock::MockServer;

const ENGLISH_MODEL: &str = "canopylabs/orpheus-v1-english";
const ARABIC_MODEL: &str = "canopylabs/orpheus-arabic-saudi";
const GROQ_VARIABLE: &str = "ZQ_GROQ_KEY";
const GROQ_KEY: &str = "zq-groq-key";

const ENGLISH: &str = "Good morning, and welcome.";
const ARABIC: &str = "صباح الخير ومرحبا بكم";
const HINDI: &str = "नमस्ते और स्वागत है";

/// One `groq` entry; the chain `speak` speaks English and hands Arabic to
/// `speak-arabic`; the alias `narrator` has a voice on each model, and
/// `alloy` one on the English model only.
fn config() -> String {
    format!(
        "[server]\nlisten = \"127.0.0.1:0\"\n\n\
         [server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n\
         [retry]\nenabled = false\n\n\
         [providers.groq]\ncredentials = [\"env:{GROQ_VARIABLE}\"]\n\n\
         [language.scripts]\narabic = \"ar\"\ndevanagari = \"hi\"\n\n\
         [voices.aliases.narrator]\n\"groq/{ENGLISH_MODEL}\" = \"troy\"\n\
         \"groq/{ARABIC_MODEL}\" = \"abdullah\"\n\n\
         [voices.aliases.alloy]\n\"groq/{ENGLISH_MODEL}\" = \"autumn\"\n\n\
         [chains.speak]\nkind = \"tts\"\ndeadline_ms = 20000\n\
         default_voice = \"narrator\"\ndefault_language = \"en\"\n\n\
         [chains.speak.languages]\nar = \"speak-arabic\"\n\n\
         [[chains.speak.steps]]\ntargets = [\"groq/{ENGLISH_MODEL}\"]\n\n\
         [chains.speak-arabic]\nkind = \"tts\"\ndeadline_ms = 20000\n\n\
         [[chains.speak-arabic.steps]]\ntargets = [\"groq/{ARABIC_MODEL}\"]\n"
    )
}

/// The gateway of [`config`], with the `groq` entry's adapter sent to
/// `groq_at` instead of Groq.
async fn gateway(groq_at: &MockServer) -> Running {
    let text = config();
    let file = ConfigFile {
        text: &text,
        name: "config.toml",
    };
    let base_url = Url::parse(&format!("{}/v1", groq_at.uri())).unwrap();
    let context = ProviderContext::new(http_client().unwrap(), Credential::new(GROQ_KEY.into()));
    let adapter = Arc::new(groq::provider_at(base_url, context));
    let provider = Provider {
        stt: Some(adapter.clone()),
        tts: Some(adapter),
    };
    let local = |providers: Providers| providers.with("groq", Strategy::Ordered, vec![provider]);
    let state = check(file, &env(&[(GROQ_VARIABLE, GROQ_KEY)]))
        .unwrap()
        .with_providers(local)
        .ready()
        .await
        .unwrap();
    Running::serve(&state, app(state.clone())).await
}

/// A request to the chain `speak` with `input` and the fields of `more`.
fn request(input: &str, more: Value) -> Value {
    let mut body = json!({ "model": "speak", "input": input });
    body.as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    body
}

/// Checks that `response` is the recorded audio from `model` in `language`,
/// after one attempt.
async fn spoke(response: reqwest::Response, model: &str, language: &str) {
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(header(&response, "x-speakmux-provider").unwrap(), "groq");
    assert_eq!(header(&response, "x-speakmux-model").unwrap(), model);
    assert_eq!(
        header(&response, "x-speakmux-attempts").unwrap(),
        format!("groq/{model} ok")
    );
    assert_eq!(header(&response, "x-speakmux-language").unwrap(), language);
    assert_eq!(header(&response, "x-speakmux-ignored"), None);
    assert_eq!(response.bytes().await.unwrap(), recorded_audio());
}

/// The model and voice of each request the provider received.
async fn sent(provider: &MockServer) -> Vec<(String, String)> {
    let bodies = spoken(provider).await;
    let pair = |body: &Value| {
        let field = |name: &str| body[name].as_str().unwrap().to_owned();
        (field("model"), field("voice"))
    };
    bodies.iter().map(pair).collect()
}

/// The alias `narrator` speaks English through `speak` and Arabic through
/// `speak-arabic`, with nothing but `input` changed; `alloy` is an alias
/// too; Hindi, which no target speaks, is refused before any call.
#[tokio::test]
async fn one_alias_and_one_chain_speak_two_languages() {
    let provider = speaking(std::time::Duration::ZERO).await;
    let gateway = gateway(&provider).await;
    let narrator = json!({ "voice": "narrator" });

    spoke(
        say(&gateway, &request(ENGLISH, narrator.clone())).await,
        ENGLISH_MODEL,
        "en",
    )
    .await;
    spoke(
        say(&gateway, &request(ARABIC, narrator)).await,
        ARABIC_MODEL,
        "ar",
    )
    .await;
    spoke(
        say(&gateway, &request(ARABIC, json!({}))).await,
        ARABIC_MODEL,
        "ar",
    )
    .await;
    let alloy = json!({ "voice": "alloy" });
    spoke(
        say(&gateway, &request(ENGLISH, alloy)).await,
        ENGLISH_MODEL,
        "en",
    )
    .await;

    let hindi = say(&gateway, &request(HINDI, json!({ "voice": "narrator" }))).await;
    assert_eq!(header(&hindi, "x-speakmux-language").unwrap(), "hi");
    assert_eq!(
        header(&hindi, "x-speakmux-attempts").unwrap(),
        format!("groq/{ENGLISH_MODEL} unsupported_language")
    );
    let refused = error_answer(hindi, 400, "unsupported_language").await;
    assert_eq!(refused["error"]["param"], "language");

    let calls = [
        (ENGLISH_MODEL, "troy"),
        (ARABIC_MODEL, "abdullah"),
        (ARABIC_MODEL, "abdullah"),
        (ENGLISH_MODEL, "autumn"),
    ];
    let expected: Vec<_> = calls
        .iter()
        .map(|(model, voice)| ((*model).to_owned(), (*voice).to_owned()))
        .collect();
    assert_eq!(sent(&provider).await, expected);
    assert!(
        spoken(&provider)
            .await
            .iter()
            .all(|body| body["input"] != HINDI)
    );
    gateway.stop().await.unwrap();
}

/// The voices of each chain list its own target and the aliases that have
/// a voice for it. No request reaches the provider: Groq's lists are fixed.
#[tokio::test]
async fn each_chain_lists_its_own_voices_and_the_aliases() {
    let provider = MockServer::start().await;
    let gateway = gateway(&provider).await;
    for (chain, model, first, aliases) in [
        (
            "speak",
            ENGLISH_MODEL,
            "autumn",
            json!(["alloy", "narrator"]),
        ),
        ("speak-arabic", ARABIC_MODEL, "fahad", json!(["narrator"])),
    ] {
        let listed = server_common::client()
            .get(gateway.url(&format!("/v1/audio/voices?model={chain}")))
            .bearer_auth(server_common::KEY)
            .send()
            .await
            .unwrap();
        assert_eq!(listed.status().as_u16(), 200, "{chain}");
        let listed: Value = listed.json().await.unwrap();
        let data = listed["data"].as_array().unwrap();
        assert_eq!(data.len(), 1, "{chain}");
        assert_eq!(data[0]["target"], format!("groq/{model}"));
        let voices = data[0]["voices"].as_array().unwrap();
        assert_eq!(voices.len(), 6, "{chain}");
        assert!(voices.iter().any(|voice| voice["id"] == first), "{chain}");
        assert_eq!(listed["aliases"], aliases, "{chain}");
    }
    assert!(provider.received_requests().await.unwrap().is_empty());
    gateway.stop().await.unwrap();
}
