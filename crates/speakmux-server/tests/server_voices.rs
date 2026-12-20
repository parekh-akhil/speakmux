//! Voice aliases and default voices through the running server: the voice
//! the provider is sent, the answer to a request without a voice, and the
//! `aliases` of `GET /v1/audio/voices`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_heard;
mod server_replay;
mod server_speech;

use serde_json::{Value, json};
use server_common::{Running, error_answer};
use server_heard::{ENGLISH, HINDI, Heard, chain, start, voices};
use server_replay::header;
use server_speech::say;

const MISSING: &str = "this field is required";

/// `narrator` has a voice on both entries, `second` only on `b`, and `lost`
/// only on `c`, which no chain of the tests reaches but `far`.
const ALIASES: &str = r#"
[voices.aliases.narrator]
a = { default = "anna", hi = "asha" }
"b/m" = "boris"

[voices.aliases.second]
b = "bella"

[voices.aliases.lost]
c = "carl"
"#;

/// A request of `text` to `model` with `fields` added.
fn request(model: &str, text: &str, fields: &Value) -> Value {
    let mut body = json!({ "model": model, "input": text });
    for (name, value) in fields.as_object().unwrap() {
        body[name] = value.clone();
    }
    body
}

/// Sends a request that must be answered.
async fn spoken(gateway: &Running, body: &Value) {
    let response = say(gateway, body).await;
    assert_eq!(response.status().as_u16(), 200, "{body}");
}

fn names(heard: &Heard) -> Vec<String> {
    heard.spoken().into_iter().map(|(voice, _)| voice).collect()
}

/// An absent or `null` voice is the chain's default one, here an alias, so
/// the provider is sent the alias's voice.
#[tokio::test]
async fn a_request_without_a_voice_is_spoken_in_the_default_voice() {
    let a = Heard::default();
    let speak = chain("speak", "tts", &["a/m"], "default_voice = \"narrator\"");
    let plain = chain("plain", "tts", &["a/m"], "default_voice = \"own-voice\"");
    let b = Heard::default();
    let c = Heard::default();
    let entries = [("a", &a), ("b", &b), ("c", &c)];
    let gateway = start(&entries, &format!("{speak}{plain}{ALIASES}")).await;

    spoken(&gateway, &request("speak", ENGLISH, &json!({}))).await;
    spoken(
        &gateway,
        &request("speak", ENGLISH, &json!({ "voice": null })),
    )
    .await;
    spoken(
        &gateway,
        &request("speak", ENGLISH, &json!({ "voice": "zoe" })),
    )
    .await;
    spoken(&gateway, &request("plain", ENGLISH, &json!({}))).await;

    assert_eq!(names(&a), ["anna", "anna", "zoe", "own-voice"]);
    gateway.stop().await.unwrap();
}

/// Neither a chain without a default voice nor a model named directly has
/// a voice to use.
#[tokio::test]
async fn a_request_without_a_voice_and_without_a_default_one_is_refused() {
    let a = Heard::default();
    let speak = chain("speak", "tts", &["a/m"], "default_voice = \"anna\"");
    let silent = chain("silent", "tts", &["a/m"], "");
    let gateway = start(&[("a", &a)], &format!("{speak}{silent}")).await;

    for model in ["silent", "a/m"] {
        for fields in [json!({}), json!({ "voice": null })] {
            let response = say(&gateway, &request(model, ENGLISH, &fields)).await;
            assert_eq!(header(&response, "x-speakmux-attempts").unwrap(), "");
            let body = error_answer(response, 400, "invalid_request").await;
            assert_eq!(body["error"]["param"], "voice", "{model}");
            assert_eq!(body["error"]["message"], MISSING, "{model}");
        }
    }
    assert!(a.spoken().is_empty());
    gateway.stop().await.unwrap();
}

/// An empty or blank voice is not an absent one: the default does not
/// stand in for it.
#[tokio::test]
async fn an_empty_or_blank_voice_is_refused_also_with_a_default_voice() {
    let a = Heard::default();
    let speak = chain("speak", "tts", &["a/m"], "default_voice = \"anna\"");
    let gateway = start(&[("a", &a)], &speak).await;

    for voice in [json!(""), json!(" \t"), json!({ "id": "" }), json!({})] {
        let body = request("speak", ENGLISH, &json!({ "voice": voice }));
        let answer = error_answer(say(&gateway, &body).await, 400, "invalid_request").await;
        assert_eq!(answer["error"]["param"], "voice", "{voice}");
        assert_ne!(answer["error"]["message"], MISSING, "{voice}");
    }
    assert!(a.spoken().is_empty());
    gateway.stop().await.unwrap();
}

/// A missing voice is judged last: after every field that is wrong in
/// itself, and after the model.
#[tokio::test]
async fn a_missing_voice_is_reported_after_the_other_fields_and_the_model() {
    let a = Heard::default();
    let gateway = start(&[("a", &a)], &chain("silent", "tts", &["a/m"], "")).await;
    let cases = [
        (
            "silent",
            json!({ "stream_format": "sse" }),
            400,
            "stream_format",
        ),
        (
            "silent",
            json!({ "response_format": "zq" }),
            400,
            "response_format",
        ),
        ("silent", json!({ "speed": 9 }), 400, "speed"),
        ("silent", json!({ "language": 1 }), 400, "language"),
        ("silent", json!({ "instructions": 1 }), 400, "instructions"),
        ("zq-nothing", json!({}), 404, "model"),
        ("silent", json!({}), 400, "voice"),
    ];

    for (model, fields, status, param) in cases {
        let response = say(&gateway, &request(model, ENGLISH, &fields)).await;
        assert_eq!(response.status().as_u16(), status, "{model} {fields}");
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["error"]["param"], param, "{model} {fields}");
    }
    gateway.stop().await.unwrap();
}

/// The alias gives each target its own voice, by the language the client
/// sent or the one found from the text. A name that is no alias is passed
/// on as written.
#[tokio::test]
async fn an_alias_is_the_voice_of_the_target_for_the_language() {
    let (a, b, c) = (Heard::default(), Heard::default(), Heard::default());
    let gateway = start(&[("a", &a), ("b", &b), ("c", &c)], ALIASES).await;
    let narrator = |text: &str, language: Value| {
        request(
            "a/m",
            text,
            &json!({ "voice": "narrator", "language": language }),
        )
    };

    spoken(&gateway, &narrator(ENGLISH, json!("hi-IN"))).await;
    spoken(&gateway, &narrator(HINDI, Value::Null)).await;
    spoken(&gateway, &narrator(HINDI, json!("en"))).await;
    let object = json!({ "voice": { "id": "narrator" } });
    spoken(&gateway, &request("b/m", HINDI, &object)).await;
    spoken(
        &gateway,
        &request("b/m", ENGLISH, &json!({ "voice": "Narrator" })),
    )
    .await;

    assert_eq!(names(&a), ["asha", "asha", "anna"]);
    assert_eq!(names(&b), ["boris", "Narrator"]);
    gateway.stop().await.unwrap();
}

/// A chain chosen by the language uses its own default voice, and that of
/// the chain the request named when it has none.
#[tokio::test]
async fn the_default_voice_is_that_of_the_chain_that_runs_or_of_the_one_named() {
    let (a, b) = (Heard::default(), Heard::default());
    let chains = [
        chain("speak", "tts", &["a/m"], "default_voice = \"anna\""),
        "[chains.speak.languages]\nhi = \"speak-hi\"\ngu = \"speak-gu\"\n\n".to_owned(),
        chain("speak-hi", "tts", &["b/m"], "default_voice = \"hema\""),
        chain("speak-gu", "tts", &["b/m"], ""),
    ];
    let gateway = start(&[("a", &a), ("b", &b)], &chains.concat()).await;

    for language in ["hi", "gu", "fr"] {
        let body = request("speak", ENGLISH, &json!({ "language": language }));
        spoken(&gateway, &body).await;
    }

    assert_eq!(names(&b), ["hema", "anna"]);
    assert_eq!(names(&a), ["anna"]);
    gateway.stop().await.unwrap();
}

/// A target an alias has no voice for is refused, also one that lists no
/// voices, and the name of the alias is neither sent nor repeated.
#[tokio::test]
async fn an_alias_without_a_voice_for_any_target_is_refused_naming_voice() {
    let (a, b, c) = (Heard::default(), Heard::default(), Heard::default());
    let speak = chain("speak", "tts", &["a/m", "b/m"], "");
    let entries = [("a", &a), ("b", &b), ("c", &c)];
    let gateway = start(&entries, &format!("{speak}{ALIASES}")).await;

    let second = request("speak", ENGLISH, &json!({ "voice": "second" }));
    let response = say(&gateway, &second).await;
    assert_eq!(
        header(&response, "x-speakmux-attempts").unwrap(),
        "a/m unsupported_capability, b/m ok"
    );
    let lost = request("speak", ENGLISH, &json!({ "voice": "lost" }));
    let answer = error_answer(say(&gateway, &lost).await, 400, "unsupported_capability").await;

    assert_eq!(answer["error"]["param"], "voice");
    assert!(!answer.to_string().contains("lost"), "{answer}");
    assert!(a.spoken().is_empty() && c.spoken().is_empty());
    assert_eq!(names(&b), ["bella"]);
    gateway.stop().await.unwrap();
}

/// A default voice that no target offers ends in an answer that says the
/// voice was the chain's own, without naming it or the alias it stands for.
/// A voice the client sent keeps the usual answer.
#[tokio::test]
async fn a_default_voice_no_target_offers_is_refused_as_the_chains() {
    let a = Heard::offers(&["anna"]);
    let (b, c) = (Heard::default(), Heard::default());
    let plain = chain("plain", "tts", &["a/m"], "default_voice = \"zed\"");
    let alias = chain("alias", "tts", &["a/m"], "default_voice = \"lost\"");
    let entries = [("a", &a), ("b", &b), ("c", &c)];
    let gateway = start(&entries, &format!("{plain}{alias}{ALIASES}")).await;
    let defaulted = "the request has no `voice`, and the `default_voice` of the chain is not \
                     offered by this model; send `voice` with one that `GET /v1/audio/voices` \
                     lists";
    let sent = "the voice is not offered by this model; `GET /v1/audio/voices` lists the voices";
    let cases = [
        (request("plain", ENGLISH, &json!({})), defaulted),
        (
            request("alias", ENGLISH, &json!({ "voice": null })),
            defaulted,
        ),
        (request("plain", ENGLISH, &json!({ "voice": "zed" })), sent),
    ];

    for (body, message) in cases {
        let response = say(&gateway, &body).await;
        let answer = error_answer(response, 400, "unsupported_capability").await;
        assert_eq!(answer["error"]["param"], "voice", "{body}");
        assert_eq!(answer["error"]["message"], message, "{body}");
    }
    assert!(a.spoken().is_empty());
    gateway.stop().await.unwrap();
}

/// With `[voices]` off, a default voice that names an alias is sent as
/// written, as any voice is.
#[tokio::test]
async fn with_aliases_off_a_default_voice_is_sent_as_written() {
    let (a, b, c) = (Heard::default(), Heard::default(), Heard::default());
    let speak = chain("speak", "tts", &["a/m"], "default_voice = \"narrator\"");
    let entries = [("a", &a), ("b", &b), ("c", &c)];
    let text = format!("[voices]\nenabled = false\n\n{speak}{ALIASES}");
    let gateway = start(&entries, &text).await;

    spoken(&gateway, &request("speak", HINDI, &json!({}))).await;

    assert_eq!(names(&a), ["narrator"]);
    gateway.stop().await.unwrap();
}

/// The aliases of a chain are those of its targets and of the chains in its
/// `languages`; `data` has the targets of the named chain alone.
#[tokio::test]
async fn the_voices_endpoint_lists_the_aliases_a_request_can_reach() {
    let listing = Heard::offers(&["anna"]);
    let (b, c) = (Heard::default(), Heard::default());
    let chains = [
        chain("speak", "tts", &["a/m"], ""),
        "[chains.speak.languages]\nar = \"speak-ar\"\nhi = \"speak-ar\"\n\n".to_owned(),
        chain("speak-ar", "tts", &["b/m"], ""),
        chain("far", "tts", &["c/m"], ""),
    ];
    let entries = [("a", &listing), ("b", &b), ("c", &c)];
    let text = format!("{}{ALIASES}", chains.concat());
    let gateway = start(&entries, &text).await;
    let anna = json!({ "id": "anna", "name": "anna", "languages": [] });

    assert_eq!(
        voices(&gateway, "speak").await,
        json!({ "object": "list", "data": [{ "target": "a/m", "voices": [anna] }],
                "aliases": ["narrator", "second"] })
    );
    assert_eq!(
        voices(&gateway, "a/m").await,
        json!({ "object": "list", "data": [anna], "aliases": ["narrator"] })
    );
    for (model, aliases) in [
        ("speak-ar", json!(["narrator", "second"])),
        ("far", json!(["lost"])),
        ("c/m", json!(["lost"])),
    ] {
        assert_eq!(voices(&gateway, model).await["aliases"], aliases, "{model}");
    }
    gateway.stop().await.unwrap();

    let off = format!("[voices]\nenabled = false\n{text}");
    let gateway = start(&entries, &off).await;
    assert_eq!(voices(&gateway, "speak").await["aliases"], json!([]));
    gateway.stop().await.unwrap();
}
