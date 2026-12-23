//! The voices of a speaking target: loaded once from its provider, and a
//! voice the target does not offer refused without a call.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use routing_fake::{
    FULL, Fake, chain_config, effective, ok, ordered, outcomes, providers, tts_request,
};
use speakmux_core::config::{ChainKind, load};
use speakmux_core::routing::chain::{Chain, ModelInfo, Provider, Providers, build_direct};
use speakmux_core::routing::limits::Limits;
use speakmux_core::speech::{ErrorKind, ProviderError, Speech, TtsProvider, TtsRequest, Voice};

fn voice(id: &str) -> Voice {
    Voice {
        id: id.to_owned(),
        name: id.to_owned(),
        languages: Vec::new(),
    }
}

fn tts_chain(targets: &[&str], providers: &Providers) -> Chain {
    let config = chain_config(ChainKind::Tts, 60_000, vec![ordered(targets)]);
    Chain::new("test", &config, &effective(), providers, Arc::default()).unwrap()
}

fn model(id: &str) -> ModelInfo {
    ModelInfo {
        id: id.to_owned(),
        kind: ChainKind::Tts,
        limits: Limits::default(),
    }
}

#[tokio::test(start_paused = true)]
async fn a_voice_the_target_does_not_offer_is_refused() {
    let listing = Fake::new("listing", [ok()]);
    let other = Fake::new("other", [ok()]);
    let built = providers(&[("listing", &[&listing]), ("other", &[&other])]).with_voices(
        "listing",
        "v",
        vec![voice("troy"), voice("autumn")],
    );
    let chain = tts_chain(&["listing/v", "other/v"], &built);

    let refused = TtsRequest {
        voice: "fahad".to_owned(),
        ..tts_request()
    };
    let routed = chain.synthesize(refused, &FULL).await.unwrap();
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("listing/v".to_owned(), "unsupported_capability"),
            ("other/v".to_owned(), "ok")
        ]
    );
    assert_eq!(listing.calls(), 0);

    let offered = TtsRequest {
        voice: "autumn".to_owned(),
        ..tts_request()
    };
    let routed = chain.synthesize(offered, &FULL).await.unwrap();
    assert_eq!(outcomes(&routed.attempts), [("listing/v".to_owned(), "ok")]);
}

/// A text-to-speech provider whose voices are given per model, and which
/// fails to list them for any other model.
struct Listing {
    voices: BTreeMap<String, Vec<Voice>>,
}

#[async_trait]
impl TtsProvider for Listing {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        Ok(Speech {
            provider_requests: Vec::new(),
            audio: Bytes::from_static(b"spoken"),
            format: request.format,
            ignored: Vec::new(),
            tokens: None,
        })
    }

    async fn voices(&self, model: &str) -> Result<Vec<Voice>, ProviderError> {
        self.voices
            .get(model)
            .cloned()
            .ok_or_else(|| ProviderError::new(ErrorKind::UnsupportedCapability, "no voice list"))
    }
}

const VOICES: &str = r#"
[providers.speaker]
kind = "openai_compatible"
base_url = "http://127.0.0.1:1/v1"
credentials = ["env:K"]

[server.auth]
enabled = false

[chains.speak]
kind = "tts"
deadline_ms = 1000

[[chains.speak.steps]]
targets = ["speaker/listed", "speaker/unlisted", "speaker/empty"]

[chains.listen]
kind = "stt"
deadline_ms = 1000

[[chains.listen.steps]]
targets = ["speaker/heard"]
"#;

/// The voices of every text-to-speech target of the chains and of the
/// direct models are asked for once: a non-empty list is checked, and an
/// empty one or a failed lookup is not.
#[tokio::test(start_paused = true)]
async fn voices_are_loaded_once_for_every_speaking_target() {
    let config = load(VOICES, "config.toml").unwrap();
    let listing = Arc::new(Listing {
        voices: BTreeMap::from([
            ("listed".to_owned(), vec![voice("troy")]),
            ("direct".to_owned(), vec![voice("autumn")]),
            ("empty".to_owned(), Vec::new()),
        ]),
    });
    let provider = Provider {
        stt: None,
        tts: Some(listing as Arc<dyn TtsProvider>),
    };
    let direct_models = BTreeMap::from([("speaker".to_owned(), vec![model("direct")])]);
    let built = Providers::new()
        .with("speaker", Default::default(), vec![provider])
        .load_voices(&config, &direct_models)
        .await;

    let speak = Chain::from_config(&config, "speak", &built).unwrap();
    let request = |voice: &str| TtsRequest {
        voice: voice.to_owned(),
        ..tts_request()
    };
    let routed = speak.synthesize(request("troy"), &FULL).await.unwrap();
    assert_eq!(
        outcomes(&routed.attempts),
        [("speaker/listed".to_owned(), "ok")]
    );
    // `unlisted` failed to list its voices, so its voices are not checked.
    let routed = speak.synthesize(request("fahad"), &FULL).await.unwrap();
    assert_eq!(
        outcomes(&routed.attempts),
        [
            ("speaker/listed".to_owned(), "unsupported_capability"),
            ("speaker/unlisted".to_owned(), "ok")
        ]
    );

    let direct = build_direct(&config, &built, &direct_models).unwrap();
    let chain = direct["speaker/direct"].get(ChainKind::Tts).unwrap();
    let error = chain.synthesize(request("troy"), &FULL).await.unwrap_err();
    assert_eq!(error.attempts()[0].outcome, Err("unsupported_capability"));
    assert!(chain.synthesize(request("autumn"), &FULL).await.is_ok());
}

/// A text-to-speech provider whose voice list never comes.
struct Silent;

#[async_trait]
impl TtsProvider for Silent {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        Ok(Speech {
            provider_requests: Vec::new(),
            audio: Bytes::from_static(b"spoken"),
            format: request.format,
            ignored: Vec::new(),
            tokens: None,
        })
    }

    async fn voices(&self, _model: &str) -> Result<Vec<Voice>, ProviderError> {
        std::future::pending().await
    }
}

/// A lookup that does not answer is given up after `direct_deadline_ms`,
/// and the voice of that target is not checked. The lookups run at the
/// same time, so three that never answer take one deadline in all.
#[tokio::test(start_paused = true)]
async fn a_voice_lookup_that_does_not_answer_is_given_up_after_the_direct_deadline() {
    let text = format!("{VOICES}\n[server]\ndirect_deadline_ms = 1500\n");
    let config = load(&text, "config.toml").unwrap();
    let provider = Provider {
        stt: None,
        tts: Some(Arc::new(Silent) as Arc<dyn TtsProvider>),
    };
    let start = tokio::time::Instant::now();

    let built = Providers::new()
        .with("speaker", Default::default(), vec![provider])
        .load_voices(&config, &BTreeMap::new())
        .await;

    // The three speaking targets of the chain wait together.
    assert_eq!(start.elapsed(), std::time::Duration::from_millis(1500));
    let speak = Chain::from_config(&config, "speak", &built).unwrap();
    let routed = speak.synthesize(tts_request(), &FULL).await.unwrap();
    assert_eq!(
        outcomes(&routed.attempts),
        [("speaker/listed".to_owned(), "ok")]
    );
}
