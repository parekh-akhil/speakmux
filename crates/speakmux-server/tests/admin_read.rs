//! What the admin API shows of the running gateway: its status, services,
//! routes, the health of their targets and the problems of its file, and
//! the playground.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;

use serde_json::{Value, json};
use server_common::{KEY, WithAdmin, browser, error_answer};
use server_replay::{
    PROVIDER_KEY, PROVIDER_VARIABLE, STT_MODEL, form, gateway, replaying, secrets,
};

const PASSWORD: &str = "correct horse battery staple";

/// The gateway of the replay tests, with display names, over `provider`,
/// with the admin API and a browser signed in to it.
async fn signed_in(provider: &wiremock::MockServer, extra: &str) -> (WithAdmin, reqwest::Client) {
    let text = gateway(&provider.uri(), 1_048_576, extra)
        .replace(
            "[providers.local]\n",
            "[providers.local]\ndisplay_name = \"Our own server\"\n",
        )
        .replace(
            "[chains.listen]\n",
            "[chains.listen]\ndisplay_name = \"Everyday listening\"\n",
        );
    let admin = WithAdmin::start(&text, &secrets()).await;
    let browser = browser();
    let response = browser
        .post(admin.url("/setup"))
        .json(&json!({ "code": admin.code.clone().unwrap(), "password": PASSWORD }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 204);
    (admin, browser)
}

async fn read(admin: &WithAdmin, browser: &reqwest::Client, path: &str) -> Value {
    let response = browser.get(admin.url(path)).send().await.unwrap();
    assert_eq!(response.status(), 200, "{path}");
    let text = response.text().await.unwrap();
    for secret in [KEY, PROVIDER_KEY, PASSWORD] {
        assert!(!text.contains(secret), "{path}: {text}");
    }
    serde_json::from_str(&text).unwrap()
}

#[tokio::test]
async fn the_status_says_what_runs_and_what_is_left_to_set_up() {
    let provider = replaying("stt_sync").await;
    let (admin, browser) = signed_in(&provider, "").await;

    let status = read(&admin, &browser, "/status").await;

    assert_eq!(status["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(status["listen"], "127.0.0.1:0");
    assert_eq!(status["authentication"], true);
    assert_eq!(status["gateway_keys"], 1);
    assert_eq!(status["services"], 1);
    assert_eq!(status["routes"], 2);
    assert!(status["started_at"].as_u64().unwrap() > 1_700_000_000);
    assert_eq!(
        status["checklist"],
        json!([
            { "id": "add_service", "done": true },
            { "id": "add_route", "done": true },
            { "id": "protect_gateway", "done": true },
        ])
    );
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn the_services_name_their_keys_by_variable_and_their_models_by_side() {
    let provider = replaying("stt_sync").await;
    let (admin, browser) = signed_in(&provider, "").await;

    let services = read(&admin, &browser, "/services").await;

    assert_eq!(
        services,
        json!([{
            "name": "local",
            "display_name": "Our own server",
            "kind": "openai_compatible",
            "base_url": format!("{}/v1", provider.uri()),
            "proxy": null,
            "passthrough": "off",
            "strategy": "ordered",
            "keys": [{
                "key": format!("env:{PROVIDER_VARIABLE}"),
                "name": PROVIDER_VARIABLE,
                "source": "env",
                "on": true,
                "set": true,
                "last_four": "0123",
                "added_at": null,
                "test": null,
                "models": null,
                "reads_billing": null,
                "proxy": null,
            }],
            "models": [
                { "id": "voice-model", "side": "tts", "formats": [], "segments": false, "words": false, "clips": false, "live": false, "streams": false },
                { "id": STT_MODEL, "side": "stt", "formats": [], "segments": true, "words": true, "clips": true, "live": false, "streams": false },
            ],
        }])
    );
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn the_routes_give_their_steps_and_switches() {
    let provider = replaying("stt_sync").await;
    let (admin, browser) = signed_in(&provider, "").await;

    let routes = read(&admin, &browser, "/routes").await;

    assert_eq!(
        routes[0],
        json!({
            "name": "listen",
            "display_name": "Everyday listening",
            "kind": "stt",
            "deadline_ms": 20000,
            "steps": [{
                "strategy": "ordered",
                "deadline_ms": 20000,
                "targets": [format!("local/{STT_MODEL}")],
            }],
            "retry": false,
            "fallback": true,
            "health": true,
            "default_voice": null,
            "default_language": null,
            "languages": {},
            "formats": [],
            "segments": true,
            "words": "all",
            "clips": true,
            "live": false,
        })
    );
    assert_eq!(routes[1]["name"], "speak");
    assert_eq!(routes[1]["display_name"], Value::Null);
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn routes_and_models_give_the_formats_and_timings_their_services_make() {
    let provider = replaying("stt_sync").await;
    // Nothing is called: the formats come from the service's own list.
    let extra = format!(
        "[providers.deepgram]\ncredentials = [\"env:{PROVIDER_VARIABLE}\"]\n\n\
         [chains.deepgram-voice]\nkind = \"tts\"\ndeadline_ms = 1000\n\n\
         [[chains.deepgram-voice.steps]]\ntargets = [\"deepgram/aura-2\"]\n\n\
         [providers.gemini]\ncredentials = [\"env:{PROVIDER_VARIABLE}\"]\n\n\
         [chains.gemini-listening]\nkind = \"stt\"\ndeadline_ms = 1000\n\n\
         [[chains.gemini-listening.steps]]\ntargets = [\"gemini/gemini-3.5-transcribe\"]\n\n\
         [providers.gnani]\ncredentials = [\"env:{PROVIDER_VARIABLE}\"]\n\n\
         [chains.gnani-listening]\nkind = \"stt\"\ndeadline_ms = 1000\n\n\
         [[chains.gnani-listening.steps]]\ntargets = [\"gnani/prisma-v2.5\"]\n\n\
         [chains.mixed-listening]\nkind = \"stt\"\ndeadline_ms = 1000\n\n\
         [[chains.mixed-listening.steps]]\n\
         targets = [\"gnani/prisma-v2.5\", \"gemini/gemini-3.5-transcribe\"]\n"
    );
    let (admin, browser) = signed_in(&provider, &extra).await;
    let made = json!(["flac", "mp3", "opus", "pcm", "wav"]);

    let routes = read(&admin, &browser, "/routes").await;
    let route = routes
        .as_array()
        .unwrap()
        .iter()
        .find(|route| route["name"] == "deepgram-voice")
        .unwrap();
    assert_eq!(route["formats"], made);
    assert_eq!(route["segments"], false);
    assert_eq!(route["words"], "none");
    // Gemini gives word timings and no segments.
    let named = |name: &str| {
        routes
            .as_array()
            .unwrap()
            .iter()
            .find(|route| route["name"] == name)
            .unwrap()
            .clone()
    };
    assert_eq!(named("gemini-listening")["segments"], false);
    assert_eq!(named("gemini-listening")["words"], "all");
    assert_eq!(named("listen")["segments"], true);
    // Gnani gives neither, so a route with both gives words from Gemini alone.
    assert_eq!(named("gnani-listening")["segments"], false);
    assert_eq!(named("gnani-listening")["words"], "none");
    assert_eq!(named("mixed-listening")["segments"], false);
    assert_eq!(named("mixed-listening")["words"], "some");
    let services = read(&admin, &browser, "/services").await;
    let deepgram = services
        .as_array()
        .unwrap()
        .iter()
        .find(|service| service["name"] == "deepgram")
        .unwrap();
    let aura = deepgram["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|model| model["id"] == "aura-2")
        .unwrap();
    assert_eq!(aura["formats"], made);
    let gnani = services
        .as_array()
        .unwrap()
        .iter()
        .find(|service| service["name"] == "gnani")
        .unwrap();
    let mut heard = gnani["models"].as_array().unwrap().iter();
    assert!(heard.all(|model| model["words"] == false && model["segments"] == false));
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn a_target_whose_key_was_rejected_rests_and_says_until_when() {
    let provider = replaying("error_auth").await;
    let (admin, browser) = signed_in(&provider, "").await;
    let before = read(&admin, &browser, "/health").await;
    assert_eq!(before["routes"][0]["targets"][0]["state"], "available");

    let refused = browser
        .post(admin.url("/playground/transcriptions"))
        .multipart(form(&[("model", "listen")]))
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status(), 502);

    let health = read(&admin, &browser, "/health").await;
    let route = &health["routes"][0];
    assert_eq!(route["name"], "listen");
    assert_eq!(route["direct"], false);
    let target = &route["targets"][0];
    assert_eq!(target["service"], "local");
    assert_eq!(target["model"], STT_MODEL);
    assert_eq!(target["key"], PROVIDER_VARIABLE);
    assert_eq!(target["state"], "resting");
    assert_eq!(target["cause"], "rejected_key");
    assert!(target["until"].as_u64().unwrap() > health["read_at"].as_u64().unwrap());
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn the_playground_transcribes_for_a_signed_in_admin_without_a_gateway_key() {
    let provider = replaying("stt_sync").await;
    let (admin, browser) = signed_in(&provider, "").await;

    let heard = browser
        .post(admin.url("/playground/transcriptions"))
        .multipart(form(&[("model", "listen")]))
        .send()
        .await
        .unwrap();

    assert_eq!(heard.status(), 200);
    assert_eq!(heard.headers().get("x-speakmux-provider").unwrap(), "local");
    let body: Value = heard.json().await.unwrap();
    assert!(body["text"].as_str().unwrap().contains("Mumbai"), "{body}");

    let models = read(&admin, &browser, "/playground/models").await;
    let ids: Vec<&str> = models["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|model| model["id"].as_str())
        .collect();
    assert!(ids.contains(&"listen") && ids.contains(&"speak"), "{ids:?}");
    let voices = browser
        .get(admin.url("/playground/voices?model=speak"))
        .send()
        .await
        .unwrap();
    assert_eq!(voices.status(), 200);

    let signed_out = server_common::browser()
        .post(admin.url("/playground/transcriptions"))
        .multipart(form(&[("model", "listen")]))
        .send()
        .await
        .unwrap();
    error_answer(signed_out, 401, "not_signed_in").await;
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn the_problems_of_the_file_are_read_again_from_disk() {
    let provider = replaying("stt_sync").await;
    let (admin, browser) = signed_in(&provider, "").await;
    let none = read(&admin, &browser, "/problems").await;
    assert_eq!(none["file"], "config.toml");
    assert_eq!(none["changed"], false);
    assert_eq!(none["problems"], json!([]));
    assert_eq!(none["warnings"], json!([]));

    let text = std::fs::read_to_string(&admin.config).unwrap();
    std::fs::write(
        &admin.config,
        text.replace("deadline_ms = 20000", "deadline_ms = 0"),
    )
    .unwrap();
    let found = read(&admin, &browser, "/problems").await;

    assert_eq!(found["changed"], true);
    let problems = found["problems"].as_array().unwrap();
    assert!(!problems.is_empty());
    assert!(
        problems
            .iter()
            .all(|problem| problem["code"] == "out_of_range")
    );
    assert!(problems[0]["line"].as_u64().is_some());
    assert!(problems[0]["column"].as_u64().is_some());

    std::fs::remove_file(&admin.config).unwrap();
    let gone = read(&admin, &browser, "/problems").await;
    assert_eq!(gone["problems"][0]["code"], "unreadable");
    admin.server.stop().await.unwrap();
}

#[tokio::test]
async fn a_model_the_manifest_does_not_list_and_a_missing_variable_are_shown() {
    let provider = replaying("stt_sync").await;
    let extra = "[providers.groq]\ncredentials = [\"env:ZQ_GROQ_NOT_SET_ANYWHERE\"]\n";
    let text = gateway(&provider.uri(), 1_048_576, "");
    let (admin, browser) = signed_in(&provider, "").await;
    std::fs::write(
        &admin.config,
        format!(
            "{text}\n{extra}\n[chains.groq-listen]\nkind = \"stt\"\ndeadline_ms = 1000\n\n\
             [[chains.groq-listen.steps]]\ntargets = [\"groq/whisper-9\"]\n"
        ),
    )
    .unwrap();

    let found = read(&admin, &browser, "/problems").await;

    assert_eq!(found["problems"], json!([]));
    assert_eq!(found["warnings"][0]["code"], "unlisted_model");
    assert_eq!(found["warnings"][0]["route"], "groq-listen");
    let unset = found["unset"].as_array().unwrap();
    assert!(
        unset.contains(&json!("ZQ_GROQ_NOT_SET_ANYWHERE")),
        "{unset:?}"
    );
    admin.server.stop().await.unwrap();
}
