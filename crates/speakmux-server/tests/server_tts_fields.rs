//! How the JSON body of a speech request is read, written as raw text so
//! that what no `serde_json::Value` can hold is covered: a field written
//! twice, escapes, members of an object that are skipped, and how deep a
//! body may nest.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;
mod server_speech;

use std::time::Duration;

use serde_json::{Value, json};
use server_common::Running;
use server_replay::{gateway, secrets};
use server_speech::{say_raw, speaking, spoken};
use wiremock::MockServer;

const JSON: Option<&str> = Some("application/json");

const NOT_JSON: &str = "the request body is not valid JSON";
const NOT_JSON_TYPE: &str = "the request must have `Content-Type: application/json`";
const NOT_AN_OBJECT: &str = "the request body must be a JSON object";
const VOICE_SHAPE: &str = "`voice` must be a string or an object `{\"id\": <string>}`";

/// The gateway over `provider`, with a body limit of 1 MiB.
async fn start(provider: &MockServer) -> Running {
    Running::start_with(&gateway(&provider.uri(), 1_048_576, ""), &secrets()).await
}

/// The fields of the last request the provider got that a body decides.
fn decided(sent: &Value) -> Value {
    let mut decided = json!({});
    for name in ["input", "voice", "response_format", "speed", "instructions"] {
        if let Some(value) = sent.get(name) {
            decided[name] = value.clone();
        }
    }
    decided
}

/// Sends each body of `cases` to one gateway, and checks that it is
/// accepted and that the provider gets the request written next to it.
async fn accepted_as_ever(cases: &[(String, Value)]) {
    let provider = speaking(Duration::ZERO).await;
    let gateway = start(&provider).await;
    for (index, (body, expected)) in cases.iter().enumerate() {
        let response = say_raw(&gateway, body.clone(), JSON).await;
        assert_eq!(response.status().as_u16(), 200, "{body}");
        let sent = spoken(&provider).await;
        assert_eq!(sent.len(), index + 1, "{body}");
        assert_eq!(&decided(&sent[index]), expected, "{body}");
    }
    gateway.stop().await.unwrap();
}

/// Every body here is accepted, and the provider gets the request written
/// next to it.
#[tokio::test]
async fn an_accepted_body_gives_the_request_it_always_gave() {
    let base = r#""model": "speak", "input": "Hi.", "voice": "troy""#;
    let cases: Vec<(String, Value)> = vec![
        // A field written twice: the last one counts, also over a first one of the wrong type.
        (
            r#"{"model":"speak","input":"one","input":"two","voice":"troy"}"#.to_owned(),
            json!({ "input": "two", "voice": "troy", "response_format": "wav" }),
        ),
        (
            r#"{"model":"speak","input":7,"input":"Hi.","voice":"troy","speed":"x","speed":2}"#
                .to_owned(),
            json!({ "input": "Hi.", "voice": "troy", "speed": 2.0, "response_format": "wav" }),
        ),
        (
            r#"{"model":7,"model":"speak","input":" ","input":"Hi.","voice":{"id":7},"voice":"troy"}"#
                .to_owned(),
            json!({ "input": "Hi.", "voice": "troy", "response_format": "wav" }),
        ),
        (
            r#"{"model":"speak","input":"Hi.","voice":"troy","speed":2,"speed":null}"#.to_owned(),
            json!({ "input": "Hi.", "voice": "troy", "response_format": "wav" }),
        ),
        // `null` counts as absent.
        (
            format!(
                r#"{{{base},"response_format":null,"speed":null,"language":null,
                    "instructions":null,"stream_format":null}}"#
            ),
            json!({ "input": "Hi.", "voice": "troy", "response_format": "wav" }),
        ),
    ];

    accepted_as_ever(&cases).await;
}

/// Fields nobody reads are skipped, and a voice object gives its `id`: each
/// body here is accepted, and the provider gets the request written next
/// to it.
#[tokio::test]
async fn skipped_fields_and_a_voice_object_give_the_request_they_always_gave() {
    let base = r#""model": "speak", "input": "Hi.", "voice": "troy""#;
    let cases: Vec<(String, Value)> = vec![
        // Fields nobody reads are skipped, whatever they hold.
        (
            format!(
                r#"{{"user":{{"a":[1,2,{{"b":null}}],"c":"\u00e9"}},{base},"n":1e3,
                    "t":true,"f":false,"z":null,"s":"x","l":[],"o":{{}}}}"#
            ),
            json!({ "input": "Hi.", "voice": "troy", "response_format": "wav" }),
        ),
        // A voice object: its `id`, and its other members skipped.
        (
            r#"{"model":"speak","input":"Hi.","voice":{"name":{"id":3},"id":"v1","x":[1,[2]]}}"#
                .to_owned(),
            json!({ "input": "Hi.", "voice": "v1", "response_format": "wav" }),
        ),
        (
            r#"{"model":"speak","input":"Hi.","voice":{"id":5,"id":"v2"}}"#.to_owned(),
            json!({ "input": "Hi.", "voice": "v2", "response_format": "wav" }),
        ),
        (
            r#"{"model":"speak","input":"Hi.","voice":{"id":"v3","id":null,"id":"v4"}}"#.to_owned(),
            json!({ "input": "Hi.", "voice": "v4", "response_format": "wav" }),
        ),
    ];

    accepted_as_ever(&cases).await;
}

/// Escapes and white space: each body here is accepted, and the provider
/// gets the request written next to it.
#[tokio::test]
async fn escapes_and_white_space_give_the_request_they_always_gave() {
    let base = r#""model": "speak", "input": "Hi.", "voice": "troy""#;
    let cases: Vec<(String, Value)> = vec![
        // Escapes, in keys, in values, and as surrogate pairs.
        (
            r#"{"mode\u006c":"spe\u0061k","in\u0070ut":"Caf\u00e9 \"q\"\n\t\\ \ud83d\ude00 \/","voice":"tr\u006fy"}"#
                .to_owned(),
            json!({ "input": "Caf\u{e9} \"q\"\n\t\\ \u{1f600} /", "voice": "troy",
                    "response_format": "wav" }),
        ),
        (
            "{\"model\":\"speak\",\"input\":\"Caf\u{e9} \u{1f600} \u{65e5}\u{672c}\",\"voice\":\"troy\"}"
                .to_owned(),
            json!({ "input": "Caf\u{e9} \u{1f600} \u{65e5}\u{672c}", "voice": "troy",
                    "response_format": "wav" }),
        ),
        // Every field, an integer and a float speed, and white space everywhere.
        (
            " \n\t{ \"model\" : \"speak\" , \"input\" : \"Hi.\" , \"voice\" : \"troy\" ,
              \"speed\" : 0.5 , \"response_format\" : \"pcm\" , \"language\" : \"en\" ,
              \"instructions\" : \"Softly.\" , \"stream_format\" : \"audio\" } \r\n"
                .to_owned(),
            json!({ "input": "Hi.", "voice": "troy", "speed": 0.5, "response_format": "pcm",
                    "instructions": "Softly." }),
        ),
        // An empty `instructions` counts as not sent.
        (
            format!(r#"{{{base},"instructions":"","language":""}}"#),
            json!({ "input": "Hi.", "voice": "troy", "response_format": "wav" }),
        ),
    ];

    accepted_as_ever(&cases).await;
}

/// A speed at each edge and in each form: each body here is accepted, and
/// the provider gets the request written next to it.
#[tokio::test]
async fn each_form_of_a_speed_gives_the_request_it_always_gave() {
    let base = r#""model": "speak", "input": "Hi.", "voice": "troy""#;
    let cases: Vec<(String, Value)> = vec![
        (
            format!(r#"{{{base},"speed":1}}"#),
            json!({ "input": "Hi.", "voice": "troy", "speed": 1.0, "response_format": "wav" }),
        ),
        (
            format!(r#"{{{base},"speed":4}}"#),
            json!({ "input": "Hi.", "voice": "troy", "speed": 4.0, "response_format": "wav" }),
        ),
        (
            format!(r#"{{{base},"speed":0.25}}"#),
            json!({ "input": "Hi.", "voice": "troy", "speed": 0.25, "response_format": "wav" }),
        ),
        (
            format!(r#"{{{base},"speed":1E0}}"#),
            json!({ "input": "Hi.", "voice": "troy", "speed": 1.0, "response_format": "wav" }),
        ),
    ];

    accepted_as_ever(&cases).await;
}

/// What a content type that names JSON may be, and what it may not.
#[tokio::test]
async fn the_content_type_is_checked_before_the_body() {
    let provider = speaking(Duration::ZERO).await;
    let gateway = start(&provider).await;
    let good = r#"{"model":"speak","input":"Hi.","voice":"troy"}"#;
    for content_type in [
        "application/json",
        "application/json; charset=utf-8",
        "Application/JSON",
        "application/problem+json",
    ] {
        let response = say_raw(&gateway, good, Some(content_type)).await;
        assert_eq!(response.status().as_u16(), 200, "{content_type}");
    }
    for content_type in [
        None,
        Some("text/plain"),
        Some("text/json"),
        Some("application/x-www-form-urlencoded"),
        Some("application/jsonx"),
        Some("multipart/form-data; boundary=zq"),
    ] {
        for body in [good, "{broken", "[1]", ""] {
            let (status, error) = answer(&gateway, body, content_type).await;
            assert_eq!(status, 400, "{content_type:?} {body}");
            assert_eq!(error["message"], NOT_JSON_TYPE, "{content_type:?} {body}");
            assert_eq!(error["param"], Value::Null);
        }
    }
    gateway.stop().await.unwrap();
}

/// The status, and the `error` object of the answer, for `body`.
async fn answer(gateway: &Running, body: &str, content_type: Option<&str>) -> (u16, Value) {
    let response = say_raw(gateway, body.to_owned(), content_type).await;
    let status = response.status().as_u16();
    let body: Value = response.json().await.unwrap();
    (status, body["error"].clone())
}

/// Bodies that are not JSON at all.
const BROKEN: [&str; 15] = [
    "",
    " ",
    "{",
    "{\"model\": \"speak\", ",
    r#"{"model":"speak","input":"Hi.","voice":"troy"} x"#,
    r#"{"model":"speak","input":"Hi.","voice":"troy"}{}"#,
    r#"{"model":"speak","input":"Hi.","voice":"troy",}"#,
    r#"{"model" "speak"}"#,
    r#"{'model':'speak'}"#,
    "{\"model\":\"spe\nak\"}",
    r#"{"model":"\ud800"}"#,
    r#"{"model":"\x"}"#,
    r#"{"model":"speak","input":"Hi.","voice":"troy","speed":1e999}"#,
    r#"{"model":"speak","input":"Hi.","voice":"troy","speed":01}"#,
    r#"{"model":"speak","input":"Hi.","voice":"troy","u":nul}"#,
];

/// Each body here is refused with the code, message and field written
/// next to it.
#[tokio::test]
async fn a_body_that_is_refused_gets_the_same_error_as_ever() {
    let provider = speaking(Duration::ZERO).await;
    let gateway = start(&provider).await;
    for body in BROKEN {
        let (status, error) = answer(&gateway, body, JSON).await;
        assert_eq!(status, 400, "{body}");
        assert_eq!(error["code"], "invalid_request", "{body}");
        assert_eq!(error["message"], NOT_JSON, "{body}");
        assert_eq!(error["param"], Value::Null, "{body}");
    }
    for body in [
        "[1, 2]",
        "[]",
        "\"Hi.\"",
        "7",
        "-1.5e2",
        "true",
        "null",
        "[[[]]]",
        "[{}, \"x\"]",
    ] {
        let (status, error) = answer(&gateway, body, JSON).await;
        assert_eq!(status, 400, "{body}");
        assert_eq!(error["message"], NOT_AN_OBJECT, "{body}");
        assert_eq!(error["param"], Value::Null, "{body}");
    }
    // A broken list is not a list that is not an object.
    for body in ["[1, 2", "[1,]", "[1 2]", "[{\"a\":}]", "nul", "\"Hi."] {
        let (status, error) = answer(&gateway, body, JSON).await;
        assert_eq!(status, 400, "{body}");
        assert_eq!(error["message"], NOT_JSON, "{body}");
    }
    assert!(spoken(&provider).await.is_empty());
    gateway.stop().await.unwrap();
}

/// A list or an object nested up to 100 deep in a field nobody reads is
/// skipped.
#[tokio::test]
async fn nesting_in_a_skipped_field_is_accepted_up_to_100_deep() {
    let provider = speaking(Duration::ZERO).await;
    let gateway = start(&provider).await;
    let deep = format!("{}1{}", "[".repeat(100), "]".repeat(100));
    let objects = format!("{}1{}", r#"{"a":"#.repeat(99), "}".repeat(99));
    for skipped in [deep, objects] {
        let body = format!(r#"{{"model":"speak","input":"Hi.","voice":"troy","x":{skipped}}}"#);
        let response = say_raw(&gateway, body.clone(), JSON).await;
        assert_eq!(response.status().as_u16(), 200, "{body}");
    }
    gateway.stop().await.unwrap();
}

/// The parser allows 128 levels of nesting in what the gateway reads, and
/// no more, as it always did: the object of a body, then a `voice` with its
/// `id` inside, and so on.
#[tokio::test]
async fn nesting_in_what_the_gateway_reads_is_held_to_128_levels() {
    let provider = speaking(Duration::ZERO).await;
    let gateway = start(&provider).await;
    let nested_id = |levels: usize| {
        let voice = format!(
            "{}\"troy\"{}",
            r#"{"id":"#.repeat(levels),
            "}".repeat(levels)
        );
        format!(r#"{{"model":"speak","input":"Hi.","voice":{voice}}}"#)
    };

    let (status, error) = answer(&gateway, &nested_id(100), JSON).await;
    assert_eq!((status, &error["message"]), (400, &json!(VOICE_SHAPE)));
    let (status, error) = answer(&gateway, &nested_id(200), JSON).await;
    assert_eq!((status, &error["message"]), (400, &json!(NOT_JSON)));
    gateway.stop().await.unwrap();
}

/// A value that is skipped is read for its structure alone, and without
/// limit on its depth.
#[tokio::test]
async fn a_skipped_value_is_checked_for_its_structure_alone() {
    let provider = speaking(Duration::ZERO).await;
    let gateway = start(&provider).await;
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    let skipped = [
        deep.clone(),
        r#""\ud800""#.to_owned(),
        "1e999".to_owned(),
        format!("{{\"a\":{deep}}}"),
    ];
    for skipped in skipped {
        let body = format!(r#"{{"model":"speak","input":"Hi.","voice":"troy","x":{skipped}}}"#);
        let response = say_raw(&gateway, body, JSON).await;
        assert_eq!(response.status().as_u16(), 200);
    }
    // What is read is held to the same JSON as before.
    for body in [
        r#"{"model":"speak","input":"Hi.","voice":"troy","x":[1,]}"#,
        r#"{"model":"speak","input":"Hi.","voice":"troy","x":{"a" 1}}"#,
        r#"{"model":"speak","input":"Hi.","voice":"troy","x":[01]}"#,
        r#"{"model":"speak","input":"Hi.","voice":"troy","x":"\x"}"#,
        r#"{"model":"speak","input":"Hi.","voice":"troy","x":"a
b"}"#,
        r#"{"model":"speak","input":"Hi.","voice":"troy","x":[[[]]}"#,
    ] {
        let (status, error) = answer(&gateway, body, JSON).await;
        assert_eq!(
            (status, &error["message"]),
            (400, &json!(NOT_JSON)),
            "{body}"
        );
    }
    gateway.stop().await.unwrap();
}
