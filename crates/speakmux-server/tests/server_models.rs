//! `GET /v1/models`, `GET /v1/models/{model}` and `GET /v1/audio/voices`:
//! what they list for a configuration of chains, a `groq` entry and an
//! `openai_compatible` entry. No provider is called for any of them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use server_common::{KEY, KEY_VARIABLE, Running, client, env, error_answer};

/// A model that may be a key written where a model belongs.
const KEY_LIKE: &str = "sk-proj-ZQ7kLmarkerNoPqRsTuVwXyZ0123456789";

/// One whose letters and digits come only in short runs.
const SHORT_KEY_LIKE: &str = "sk-ZQ.model-marker";

const ENGLISH: &str = "groq/canopylabs/orpheus-v1-english";
const ENGLISH_VOICES: [&str; 6] = ["autumn", "diana", "hannah", "austin", "daniel", "troy"];

/// A `groq` entry narrowed to one model a side, an `openai_compatible`
/// entry with a model that serves both sides and two key-like ones, and
/// a chain of each kind. `speak` names its first target twice. The address
/// of `local` answers nothing, so a call to it would fail.
fn text() -> String {
    format!(
        "[server]\nlisten = \"127.0.0.1:0\"\n\n\
         [server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n\
         [providers.groq]\nkind = \"groq\"\ncredentials = [\"env:ZQ_A\", \"env:ZQ_B\"]\n\
         stt_models = [\"whisper-large-v3\"]\ntts_models = [\"canopylabs/orpheus-v1-english\"]\n\n\
         [providers.local]\nkind = \"openai_compatible\"\nbase_url = \"http://127.0.0.1:9/v1\"\n\
         credentials = [\"env:ZQ_A\"]\nstt_models = [\"both\", \"{KEY_LIKE}\", \"{SHORT_KEY_LIKE}\"]\n\
         tts_models = [\"both\", \"{KEY_LIKE}\", \"{SHORT_KEY_LIKE}\"]\n\n\
         [chains.speak]\nkind = \"tts\"\ndeadline_ms = 20000\n\n\
         [[chains.speak.steps]]\ntargets = [\"{ENGLISH}\", \"local/{KEY_LIKE}\"]\n\n\
         [[chains.speak.steps]]\ntargets = [\"{ENGLISH}\", \"groq/canopylabs/orpheus-arabic-saudi\"]\n\n\
         [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.listen.steps]]\ntargets = [\"groq/whisper-large-v3\"]\n"
    )
}

fn secrets() -> BTreeMap<String, String> {
    env(&[("ZQ_A", "zq-key-a"), ("ZQ_B", "zq-key-b")])
}

async fn start() -> Running {
    Running::start_with(&text(), &secrets()).await
}

/// The answer to `GET path` with the gateway key. It carries the attempts
/// header, empty, as every answer does.
async fn get(gateway: &Running, path: &str) -> reqwest::Response {
    let response = client()
        .get(gateway.url(path))
        .header("authorization", format!("Bearer {KEY}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.headers()["x-speakmux-attempts"], "", "{path}");
    response
}

async fn body(gateway: &Running, path: &str) -> Value {
    let response = get(gateway, path).await;
    assert_eq!(response.status().as_u16(), 200, "{path}");
    response.json().await.unwrap()
}

fn ids(voices: &Value) -> Vec<&str> {
    let voices = voices.as_array().unwrap();
    voices
        .iter()
        .map(|voice| voice["id"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn the_list_holds_every_chain_and_direct_model_that_may_be_shown() {
    let now = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    };
    let before = now();
    let gateway = start().await;
    let after = now();

    let list = body(&gateway, "/v1/models").await;

    let created = list["data"][0]["created"].as_u64().unwrap();
    assert!((before..=after).contains(&created), "{created}");
    let model = |id: &str, owner: &str, kinds: &[&str]| {
        json!({ "id": id, "object": "model", "created": created, "owned_by": owner,
                "speakmux": { "kinds": kinds } })
    };
    assert_eq!(
        list,
        json!({ "object": "list", "data": [
            model("listen", "speakmux", &["stt"]),
            model("speak", "speakmux", &["tts"]),
            model(ENGLISH, "groq", &["tts"]),
            model("groq/whisper-large-v3", "groq", &["stt"]),
            model("local/both", "local", &["stt", "tts"]),
        ] })
    );
    assert_eq!(body(&gateway, "/v1/models").await, list);
    gateway.stop().await.unwrap();
}

/// Without `stt_models` and `tts_models` an entry of a kind that lists its
/// models serves them all.
#[tokio::test]
async fn an_entry_without_lists_of_its_own_shows_its_kinds_models() {
    let text = format!(
        "[server]\nlisten = \"127.0.0.1:0\"\n\n[server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n\
         [providers.groq]\nkind = \"groq\"\ncredentials = [\"env:ZQ_A\"]\n"
    );
    let gateway = Running::start_with(&text, &secrets()).await;

    let list = body(&gateway, "/v1/models").await;

    assert_eq!(
        ids(&list["data"]),
        [
            "groq/canopylabs/orpheus-arabic-saudi",
            ENGLISH,
            "groq/whisper-large-v3",
            "groq/whisper-large-v3-turbo",
        ]
    );
    gateway.stop().await.unwrap();
}

/// The models of public model hubs and vendors are listed under the names
/// they have, and a chain by the rule for names, however long its words.
#[tokio::test]
async fn models_with_capitals_and_dots_are_listed() {
    let chain = "transcriptionwithoutseparators";
    let text = format!(
        "[server]\nlisten = \"127.0.0.1:0\"\n\n[server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n\
         [providers.local]\nkind = \"openai_compatible\"\nbase_url = \"http://127.0.0.1:9/v1\"\n\
         credentials = [\"env:ZQ_A\"]\nstt_models = [\"Systran/faster-whisper-large-v3\"]\n\
         tts_models = [\"gemini-2.5-flash-preview-tts\"]\n\n\
         [chains.{chain}]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.{chain}.steps]]\ntargets = [\"local/Systran/faster-whisper-large-v3\"]\n"
    );
    let gateway = Running::start_with(&text, &secrets()).await;

    let list = body(&gateway, "/v1/models").await;

    assert_eq!(
        ids(&list["data"]),
        [
            chain,
            "local/Systran/faster-whisper-large-v3",
            "local/gemini-2.5-flash-preview-tts",
        ]
    );
    gateway.stop().await.unwrap();
}

/// A chain or an entry whose name is too long to be shown may be named by a
/// request, but is in no list.
#[tokio::test]
async fn a_chain_and_an_entry_with_a_name_too_long_to_show_are_not_listed() {
    let chain = "a-chain-name-of-more-than-32-characters";
    let entry = "an-entry-name-of-more-than-32-characters";
    let text = format!(
        "[server]\nlisten = \"127.0.0.1:0\"\n\n[server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n\
         [providers.{entry}]\nkind = \"openai_compatible\"\nbase_url = \"http://127.0.0.1:9/v1\"\n\
         credentials = [\"env:ZQ_A\"]\ntts_models = [\"both\"]\n\n\
         [providers.local]\nkind = \"openai_compatible\"\nbase_url = \"http://127.0.0.1:9/v1\"\n\
         credentials = [\"env:ZQ_A\"]\ntts_models = [\"both\"]\n\n\
         [chains.{chain}]\nkind = \"tts\"\ndeadline_ms = 20000\n\n\
         [[chains.{chain}.steps]]\ntargets = [\"{entry}/both\"]\n"
    );
    let gateway = Running::start_with(&text, &secrets()).await;

    let list = body(&gateway, "/v1/models").await;

    assert_eq!(ids(&list["data"]), ["local/both"]);
    for model in [chain.to_owned(), format!("{entry}/both")] {
        body(&gateway, &format!("/v1/audio/voices?model={model}")).await;
        let response = get(&gateway, &format!("/v1/models/{model}")).await;
        error_answer(response, 404, "model_not_found").await;
    }
    gateway.stop().await.unwrap();
}

#[tokio::test]
async fn one_model_is_its_entry_of_the_list() {
    let gateway = start().await;
    let list = body(&gateway, "/v1/models").await;

    for (place, path) in [
        (0, "listen"),
        (2, ENGLISH),
        (2, "groq%2Fcanopylabs%2Forpheus-v1-english"),
    ] {
        let one = body(&gateway, &format!("/v1/models/{path}")).await;
        assert_eq!(one, list["data"][place], "{path}");
    }
    let hidden = [KEY_LIKE, SHORT_KEY_LIKE].map(|model| format!("local/{model}"));
    let [long, short] = hidden.each_ref().map(String::as_str);
    for path in ["zq-nothing", "groq", "listen/", long, short, "%FF"] {
        let response = get(&gateway, &format!("/v1/models/{path}")).await;
        let answer = error_answer(response, 404, "model_not_found").await;
        assert_eq!(answer["error"]["param"], "model", "{path}");
        assert!(
            !answer.to_string().to_lowercase().contains("zq"),
            "{answer}"
        );
    }
    gateway.stop().await.unwrap();
}

#[tokio::test]
async fn a_direct_model_lists_its_voices() {
    let gateway = start().await;

    let english = body(&gateway, &format!("/v1/audio/voices?model={ENGLISH}")).await;
    let escaped = ENGLISH.replace('/', "%2F");
    let same = body(&gateway, &format!("/v1/audio/voices?zq=1&model={escaped}")).await;
    let unknown = body(&gateway, "/v1/audio/voices?model=local/both").await;

    assert_eq!(english["object"], "list");
    assert_eq!(ids(&english["data"]), ENGLISH_VOICES);
    assert_eq!(
        english["data"][5],
        json!({ "id": "troy", "name": "Troy", "languages": ["en"] })
    );
    assert_eq!(same, english);
    assert_eq!(
        unknown,
        json!({ "object": "list", "data": [], "aliases": [] })
    );
    gateway.stop().await.unwrap();
}

/// Each target once, whatever its number of keys and of steps, in the order
/// of the steps. A target not served directly is there too.
#[tokio::test]
async fn a_chain_lists_the_voices_of_each_target() {
    let gateway = start().await;

    let list = body(&gateway, "/v1/audio/voices?model=speak").await;

    let data = list["data"].as_array().unwrap();
    let targets: Vec<&str> = data
        .iter()
        .map(|group| group["target"].as_str().unwrap())
        .collect();
    assert_eq!(
        targets,
        [
            ENGLISH,
            "local/(model not shown)",
            "groq/canopylabs/orpheus-arabic-saudi",
        ]
    );
    assert_eq!(ids(&data[0]["voices"]), ENGLISH_VOICES);
    assert_eq!(data[1]["voices"], json!([]));
    assert_eq!(
        ids(&data[2]["voices"]),
        ["abdullah", "fahad", "sultan", "lulwa", "noura", "aisha"]
    );
    gateway.stop().await.unwrap();
}

#[tokio::test]
async fn a_model_without_voices_to_list_is_an_error() {
    let gateway = start().await;
    let cases = [
        ("", 400, "invalid_request"),
        ("?zq=1", 400, "invalid_request"),
        ("?model=", 400, "invalid_request"),
        ("?model=speak&model=listen", 400, "invalid_request"),
        ("?model=listen", 400, "chain_kind_mismatch"),
        ("?model=groq/whisper-large-v3", 400, "chain_kind_mismatch"),
        ("?model=zq-nothing", 404, "model_not_found"),
        ("?model=groq/zq-nothing", 404, "model_not_found"),
    ];

    for (query, status, code) in cases {
        let response = get(&gateway, &format!("/v1/audio/voices{query}")).await;
        let answer = error_answer(response, status, code).await;
        assert_eq!(answer["error"]["param"], "model", "{query}");
        assert!(!answer.to_string().contains("zq"), "{answer}");
    }
    gateway.stop().await.unwrap();
}

#[tokio::test]
async fn the_lists_need_a_gateway_key() {
    let gateway = start().await;
    for path in [
        "/v1/models",
        "/v1/models/listen",
        "/v1/audio/voices?model=speak",
    ] {
        let response = client().get(gateway.url(path)).send().await.unwrap();
        error_answer(response, 401, "invalid_api_key").await;
    }
    gateway.stop().await.unwrap();
}
