//! The `[language]` section of a loaded configuration reaches the chains
//! built from it: the chains of the file and the direct chains.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_fake;

use std::collections::BTreeMap;

use routing_fake::{FULL, Fake, ok, providers};
use speakmux_core::config::{ChainKind, load};
use speakmux_core::routing::chain::{Chain, ModelInfo, Providers, build_direct};
use speakmux_core::routing::limits::Limits;
use speakmux_core::speech::SttRequest;

const FILE: &str = r#"
[providers.groq]
credentials = ["env:K1"]

[chains.listen]
kind = "stt"
deadline_ms = 1000

[[chains.listen.steps]]
targets = ["groq/whisper"]
"#;

fn english_only() -> ModelInfo {
    ModelInfo {
        id: "whisper".to_owned(),
        kind: ChainKind::Stt,
        limits: Limits {
            languages: vec!["en".to_owned()],
            ..Limits::default()
        },
    }
}

fn in_hindi() -> SttRequest {
    SttRequest {
        language: Some("hi".to_owned()),
        ..routing_fake::stt_request()
    }
}

fn config(enforce: Option<bool>) -> speakmux_core::config::Config {
    let section = enforce.map_or_else(String::new, |on| format!("\n[language]\nenforce = {on}\n"));
    load(&format!("{FILE}{section}"), "config.toml").unwrap()
}

fn known(fake: &std::sync::Arc<Fake>) -> Providers {
    providers(&[("groq", &[fake])]).with_model("groq", english_only())
}

/// With `enforce` on, by default or written, the model is refused the
/// request and not called; with `enforce = false` it is called.
#[tokio::test(start_paused = true)]
async fn enforce_of_the_file_reaches_a_chain_of_the_file() {
    for (enforce, called) in [(None, 0), (Some(true), 0), (Some(false), 1)] {
        let fake = Fake::new("groq", [ok()]);
        let chain = Chain::from_config(&config(enforce), "listen", &known(&fake)).unwrap();

        let result = chain.transcribe(in_hindi(), &FULL).await;

        assert_eq!(result.is_ok(), called == 1, "{enforce:?}");
        assert_eq!(fake.calls(), called, "{enforce:?}");
        if called == 0 {
            assert_eq!(result.unwrap_err().code(), "unsupported_language");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn enforce_of_the_file_reaches_a_direct_model() {
    let models = BTreeMap::from([("groq".to_owned(), vec![english_only()])]);
    for (enforce, called) in [(None, 0), (Some(true), 0), (Some(false), 1)] {
        let fake = Fake::new("groq", [ok()]);
        let direct = build_direct(&config(enforce), &known(&fake), &models).unwrap();
        let chain = direct["groq/whisper"].get(ChainKind::Stt).unwrap();

        let result = chain.transcribe(in_hindi(), &FULL).await;

        assert_eq!(result.is_ok(), called == 1, "{enforce:?}");
        assert_eq!(fake.calls(), called, "{enforce:?}");
        if called == 0 {
            assert_eq!(result.unwrap_err().code(), "unsupported_language");
        }
    }
}
