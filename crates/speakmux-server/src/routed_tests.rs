//! A chain that `languages` names and the server does not hold: a fault of
//! the gateway, which a checked configuration cannot have.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use speakmux_core::config::load;
use speakmux_core::routing::chain::build_all;
use speakmux_providers::registry::targets;

use super::*;
use crate::app::Source;

const FILE: &str = r#"
[server.auth]
enabled = false

[providers.local]
kind = "openai_compatible"
base_url = "http://127.0.0.1:9/v1"
credentials = ["env:ZQ_KEY"]
stt_models = ["m"]

[chains.listen]
kind = "stt"
deadline_ms = 1000
[[chains.listen.steps]]
targets = ["local/m"]
[chains.listen.languages]
ar = "listen-ar"

[chains.listen-ar]
kind = "stt"
deadline_ms = 1000
[[chains.listen-ar.steps]]
targets = ["local/m"]
"#;

#[test]
fn a_chosen_chain_that_was_not_built_is_no_error_of_the_request() {
    let config = load(FILE, "config.toml").unwrap();
    let env = BTreeMap::from([("ZQ_KEY".to_owned(), "zq-key".to_owned())]);
    let targets = targets(&config, &env).unwrap();
    let clients = targets.clients().clone();
    let providers = targets.providers();
    let mut chains = build_all(&config, &providers).unwrap();
    chains.remove("listen-ar").unwrap();
    let source = Source {
        config,
        text: FILE.to_owned(),
        file: "config.toml".to_owned(),
        admin: None,
        usage: None,
        reload: None,
        providers,
        clients,
        openai_reader: None,
        sessions: crate::realtime::Places::default(),
        passing: BTreeMap::new(),
        agents: BTreeMap::new(),
        metrics: None,
        latest: crate::metrics::otlp::Latest::default(),
        telemetry: crate::telemetry::Telemetry::default(),
    };
    let state = AppState::new(chains, BTreeMap::new(), None, source, 1024);
    let find = |sent| Route::find(&state, "listen", sent, Request::Transcription);

    let answer = find(Some("ar")).err().unwrap();

    let expected = ApiError::new(Code::ChainExhausted, NO_CHAIN).into_response();
    assert_eq!(answer.status(), expected.status());
    assert_eq!(answer.headers()[headers::LANGUAGE], "ar");
    assert!(find(Some("hi")).is_ok());
}
