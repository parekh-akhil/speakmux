//! Voices and languages from the web page: the aliases with their display
//! names and the language settings read, and every change to them saved to
//! the file and used by the next request without a restart.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;
mod settings_common;

use serde_json::{Value, json};
use server_common::error_answer;
use settings_common::Gateway;

/// A speech route through `alpha` and an alias with a voice for it.
const SPEECH: &str = "\n# Speech.\n[chains.speak]\nkind = \"tts\"\ndeadline_ms = 20000\n\
                      default_voice = \"narrator\"\n\n\
                      [[chains.speak.steps]]\ntargets = [\"alpha/canopylabs/orpheus-v1-english\"]\n\n\
                      [voices.aliases.narrator]\nalpha = { default = \"troy\", hi = \"arjun\" }\n";

async fn start() -> Gateway {
    Gateway::start_from(false, true, SPEECH).await
}

fn route<'a>(routes: &'a Value, name: &str) -> &'a Value {
    routes
        .as_array()
        .unwrap()
        .iter()
        .find(|route| route["name"] == name)
        .unwrap()
}

#[tokio::test]
async fn the_aliases_and_language_settings_are_read() {
    let gateway = start().await;

    let voices = gateway.get("/voices").await;
    let routes = gateway.get("/routes").await;

    assert_eq!(voices["enabled"], true);
    assert_eq!(voices["aliases"][0]["name"], "narrator");
    assert_eq!(voices["aliases"][0]["display_name"], Value::Null);
    assert_eq!(voices["aliases"][0]["voices"][0]["target"], "alpha");
    assert_eq!(voices["aliases"][0]["voices"][0]["voice"], "troy");
    assert_eq!(
        voices["aliases"][0]["voices"][0]["languages"]["hi"],
        "arjun"
    );
    assert_eq!(voices["language"]["detect"], true);
    assert_eq!(voices["language"]["enforce"], true);
    assert_eq!(voices["language"]["min_share_percent"], 20);
    assert_eq!(voices["language"]["scripts"]["devanagari"], "hi");
    assert_eq!(route(&routes, "speak")["default_voice"], "narrator");
    assert_eq!(route(&routes, "speak")["default_language"], Value::Null);
    assert_eq!(route(&routes, "listen")["languages"], json!({}));
}

#[tokio::test]
async fn an_alias_is_added_named_and_renamed_with_the_default_voice() {
    let gateway = start().await;

    let saved = gateway
        .save(json!([
            {
                "op": "add_alias",
                "name": "news",
                "display_name": "News reader",
                "voices": [{ "target": "alpha/canopylabs/orpheus-v1-english", "voice": "hannah" }]
            },
            { "op": "alias_display_name", "alias": "narrator", "display_name": "House voice" },
            { "op": "rename_alias", "from": "narrator", "to": "house" },
            { "op": "route_language", "route": "speak", "language": "en" }
        ]))
        .await;
    assert_eq!(saved.status(), 200);

    let voices = gateway.get("/voices").await;
    let names: Vec<_> = voices["aliases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|alias| (alias["name"].clone(), alias["display_name"].clone()))
        .collect();
    assert_eq!(
        names,
        [
            (json!("house"), json!("House voice")),
            (json!("news"), json!("News reader")),
        ]
    );
    let routes = gateway.get("/routes").await;
    assert_eq!(route(&routes, "speak")["default_voice"], "house");
    assert_eq!(route(&routes, "speak")["default_language"], "en");
    let file = gateway.file();
    assert!(file.contains("# The gateway of the settings tests. This comment stays."));
    assert!(file.contains("[voices.aliases.news]"), "{file}");
    assert!(file.contains("house = \"House voice\""), "{file}");
}

#[tokio::test]
async fn an_alias_in_use_is_not_removed_and_nothing_is_written() {
    let gateway = start().await;
    let before = gateway.file();

    let refused = gateway
        .save(json!([{ "op": "remove_alias", "name": "narrator" }]))
        .await;

    error_answer(refused, 422, "invalid_change").await;
    assert_eq!(gateway.file(), before);

    let saved = gateway
        .save(json!([
            { "op": "route_voice", "route": "speak", "voice": "tara" },
            { "op": "remove_alias", "name": "narrator" }
        ]))
        .await;
    assert_eq!(saved.status(), 200);
    assert_eq!(gateway.get("/voices").await["aliases"], json!([]));
}

#[tokio::test]
async fn a_voice_for_one_service_and_the_language_switches_are_saved() {
    let gateway = start().await;

    let saved = gateway
        .save(json!([
            { "op": "alias_voice", "alias": "narrator", "target": "alpha", "voice": "daniel" },
            { "op": "language", "switch": "detect", "on": false },
            { "op": "language", "switch": "enforce", "on": false }
        ]))
        .await;
    assert_eq!(saved.status(), 200);

    let voices = gateway.get("/voices").await;
    assert_eq!(voices["aliases"][0]["voices"][0]["voice"], "daniel");
    assert_eq!(
        voices["aliases"][0]["voices"][0]["languages"]["hi"],
        "arjun"
    );
    assert_eq!(voices["language"]["detect"], false);
    assert_eq!(voices["language"]["enforce"], false);
    assert!(
        gateway
            .file()
            .contains("[language]\ndetect = false\nenforce = false")
    );
}

#[tokio::test]
async fn a_change_that_leaves_a_problem_writes_nothing() {
    let gateway = start().await;
    let before = gateway.file();

    let bad_language = gateway
        .save(json!([{ "op": "route_language", "route": "speak", "language": "not a code" }]))
        .await;
    let unknown_service = gateway
        .save(json!([{
            "op": "add_alias",
            "name": "news",
            "voices": [{ "target": "nowhere", "voice": "hannah" }]
        }]))
        .await;
    let bad_name = gateway
        .save(json!([{ "op": "rename_alias", "from": "narrator", "to": "House Voice" }]))
        .await;

    for refused in [bad_language, unknown_service, bad_name] {
        assert_eq!(refused.status(), 422);
    }
    assert_eq!(gateway.file(), before);
}

#[tokio::test]
async fn the_rupee_rate_is_saved_read_back_and_refused_out_of_range() {
    let gateway = start().await;
    assert_eq!(gateway.get("/usage").await["inr_per_usd"], 92.37);
    assert_eq!(gateway.get("/usage").await["default_inr_per_usd"], 92.37);

    let saved = gateway
        .save(json!([{ "op": "usage_rate", "inr_per_usd": 85.456 }]))
        .await;
    assert_eq!(saved.status(), 200);
    assert_eq!(gateway.get("/usage").await["inr_per_usd"], 85.46);
    assert!(gateway.file().contains("[usage]\ninr_per_usd = 85.46"));

    let before = gateway.file();
    for rate in [json!(0), json!(-1), json!(10_000.5)] {
        let refused = gateway
            .save(json!([{ "op": "usage_rate", "inr_per_usd": rate }]))
            .await;
        error_answer(refused, 422, "invalid_change").await;
    }
    assert_eq!(gateway.file(), before);

    let reset = gateway
        .save(json!([{ "op": "usage_rate", "inr_per_usd": null }]))
        .await;
    assert_eq!(reset.status(), 200);
    assert_eq!(gateway.get("/usage").await["inr_per_usd"], 92.37);
}
