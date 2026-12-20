//! The error a speech request gets for each wrong field of its JSON body:
//! the code, the message and the field it names, and which field is named
//! when several are wrong.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;
mod server_speech;

use std::time::Duration;

use serde_json::Value;
use server_common::Running;
use server_replay::{gateway, secrets};
use server_speech::{say_raw, speaking, spoken};
use wiremock::MockServer;

const JSON: Option<&str> = Some("application/json");

const NOT_TEXT: &str = "this field must be a string";
const MISSING: &str = "this field is required";
const NOTHING_TO_SAY: &str = "`input` must hold text to speak, not only whitespace";
const NO_VOICE: &str = "`voice` must name a voice";
const VOICE_SHAPE: &str = "`voice` must be a string or an object `{\"id\": <string>}`";
const UNKNOWN_FORMAT: &str =
    "`response_format` must be `wav`, `mp3`, `opus`, `flac`, `pcm`, `ogg`, `webm` or `m4a`";
const AAC: &str = "`response_format` `aac` is not supported by the gateway";
const SPEED_RANGE: &str = "`speed` must be a number from 0.25 to 4.0";
const STREAM_FORMATS: &str =
    "`stream_format` must be `audio`: the answer is the audio, not server-sent events";

/// The gateway over `provider`, with a body limit of 1 MiB.
async fn start(provider: &MockServer) -> Running {
    Running::start_with(&gateway(&provider.uri(), 1_048_576, ""), &secrets()).await
}

/// The status, and the `error` object of the answer, for `body`.
async fn answer(gateway: &Running, body: &str, content_type: Option<&str>) -> (u16, Value) {
    let response = say_raw(gateway, body.to_owned(), content_type).await;
    let status = response.status().as_u16();
    let body: Value = response.json().await.unwrap();
    (status, body["error"].clone())
}

/// Each line is the message, the field and the code of the error a body
/// gets, and the body; `BASE` stands for a valid `model`, `input` and
/// `voice`. Where several fields are wrong, the first of `model`, `input`,
/// `voice`, `stream_format`, `response_format`, `speed`, `language` and
/// `instructions` is the one named. A missing `voice` comes after them all:
/// it is an error of the model too, which may have a default one.
const REFUSED: &str = r#"
NOT_TEXT model invalid_request {"model":7,"input":"Hi.","voice":"troy"}
MISSING model invalid_request {"input":"Hi.","voice":"troy"}
MISSING model invalid_request {"model":null,"input":"Hi.","voice":"troy"}
NOT_TEXT input invalid_request {"model":"speak","input":["Hi."],"voice":"troy"}
MISSING input invalid_request {"model":"speak","input":null,"voice":"troy"}
NOTHING_TO_SAY input invalid_request {"model":"speak","input":"\n\t ","voice":"troy"}
MISSING voice invalid_request {"model":"speak","input":"Hi."}
MISSING voice invalid_request {"model":"speak","input":"Hi.","voice":null}
NO_VOICE voice invalid_request {"model":"speak","input":"Hi.","voice":" "}
NO_VOICE voice invalid_request {"model":"speak","input":"Hi.","voice":{"id":" "}}
VOICE_SHAPE voice invalid_request {"model":"speak","input":"Hi.","voice":{}}
VOICE_SHAPE voice invalid_request {"model":"speak","input":"Hi.","voice":{"name":"troy"}}
VOICE_SHAPE voice invalid_request {"model":"speak","input":"Hi.","voice":{"id":null}}
VOICE_SHAPE voice invalid_request {"model":"speak","input":"Hi.","voice":{"id":["troy"],"name":"troy"}}
VOICE_SHAPE voice invalid_request {"model":"speak","input":"Hi.","voice":{"id":"troy","id":7}}
VOICE_SHAPE voice invalid_request {"model":"speak","input":"Hi.","voice":{"id":{"id":"troy"}}}
VOICE_SHAPE voice invalid_request {"model":"speak","input":"Hi.","voice":[{"id":"troy"}]}
VOICE_SHAPE voice invalid_request {"model":"speak","input":"Hi.","voice":7}
VOICE_SHAPE voice invalid_request {"model":"speak","input":"Hi.","voice":true}
NOT_TEXT language invalid_request {BASE,"language":true}
NOT_TEXT language invalid_request {BASE,"language":{"a":[1]}}
NOT_TEXT instructions invalid_request {BASE,"instructions":1.5}
NOT_TEXT instructions invalid_request {BASE,"instructions":["a",{"b":null}]}
STREAM_FORMATS stream_format invalid_request {BASE,"stream_format":"sse"}
NOT_TEXT stream_format invalid_request {BASE,"stream_format":5}
UNKNOWN_FORMAT response_format invalid_request {BASE,"response_format":"zq"}
UNKNOWN_FORMAT response_format invalid_request {BASE,"response_format":"WAV"}
NOT_TEXT response_format invalid_request {BASE,"response_format":3}
AAC response_format unsupported_format {BASE,"response_format":"aac"}
SPEED_RANGE speed invalid_request {BASE,"speed":"fast"}
SPEED_RANGE speed invalid_request {BASE,"speed":"2"}
SPEED_RANGE speed invalid_request {BASE,"speed":true}
SPEED_RANGE speed invalid_request {BASE,"speed":[1]}
SPEED_RANGE speed invalid_request {BASE,"speed":{"a":1}}
SPEED_RANGE speed invalid_request {BASE,"speed":0.2499}
SPEED_RANGE speed invalid_request {BASE,"speed":4.0001}
SPEED_RANGE speed invalid_request {BASE,"speed":0}
SPEED_RANGE speed invalid_request {BASE,"speed":-1}
SPEED_RANGE speed invalid_request {BASE,"speed":5}
SPEED_RANGE speed invalid_request {BASE,"speed":99999999999999999999999}
NOT_TEXT input invalid_request {"model":"speak","input":"Hi.","input":7,"voice":"troy"}
VOICE_SHAPE voice invalid_request {"model":"speak","input":"Hi.","voice":"troy","voice":{"id":7}}
SPEED_RANGE speed invalid_request {BASE,"speed":2,"speed":9}
SPEED_RANGE speed invalid_request {BASE,"speed":2,"speed":"x"}
MISSING model invalid_request {"model":"speak","model":null,"input":"Hi.","voice":"troy"}
NOT_TEXT model invalid_request {"model":7,"input":7,"voice":7,"speed":7}
MISSING model invalid_request {"instructions":1,"language":1,"speed":9,"input":7}
NOT_TEXT input invalid_request {"model":"speak","voice":7,"input":7}
NOTHING_TO_SAY input invalid_request {"model":"speak","input":" ","voice":7}
VOICE_SHAPE voice invalid_request {"model":"speak","input":"Hi.","voice":7,"stream_format":"sse"}
NO_VOICE voice invalid_request {"model":"speak","input":"Hi.","voice":" ","stream_format":"sse"}
STREAM_FORMATS stream_format invalid_request {BASE,"response_format":"zq","stream_format":"sse"}
NOT_TEXT stream_format invalid_request {BASE,"response_format":"zq","stream_format":7}
NOT_TEXT response_format invalid_request {BASE,"speed":9,"response_format":3}
AAC response_format unsupported_format {BASE,"speed":9,"response_format":"aac"}
UNKNOWN_FORMAT response_format invalid_request {BASE,"speed":9,"response_format":"zq"}
SPEED_RANGE speed invalid_request {BASE,"language":1,"speed":9}
NOT_TEXT language invalid_request {BASE,"instructions":1,"language":1}
"#;

/// The text of the message that `name` stands for in [`REFUSED`].
fn message(name: &str) -> &'static str {
    match name {
        "NOT_TEXT" => NOT_TEXT,
        "MISSING" => MISSING,
        "NOTHING_TO_SAY" => NOTHING_TO_SAY,
        "NO_VOICE" => NO_VOICE,
        "VOICE_SHAPE" => VOICE_SHAPE,
        "STREAM_FORMATS" => STREAM_FORMATS,
        "UNKNOWN_FORMAT" => UNKNOWN_FORMAT,
        "AAC" => AAC,
        "SPEED_RANGE" => SPEED_RANGE,
        other => panic!("no message called {other}"),
    }
}

/// The error of each wrong body: code, message and field.
#[tokio::test]
async fn a_wrong_field_gets_the_same_code_message_and_field_as_ever() {
    let provider = speaking(Duration::ZERO).await;
    let gateway = start(&provider).await;
    let base = r#""model":"speak","input":"Hi.","voice":"troy""#;

    for line in REFUSED.lines().filter(|line| !line.is_empty()) {
        let mut parts = line.splitn(4, ' ');
        let (name, param, code, body) = (
            parts.next().unwrap(),
            parts.next().unwrap(),
            parts.next().unwrap(),
            parts.next().unwrap().replace("{BASE", &format!("{{{base}")),
        );
        let (status, error) = answer(&gateway, &body, JSON).await;
        assert_eq!(status, 400, "{body}");
        assert_eq!(error["code"], code, "{body}");
        assert_eq!(error["message"], message(name), "{body}");
        assert_eq!(error["param"], param, "{body}");
        assert_eq!(error["type"], "invalid_request_error", "{body}");
    }
    assert!(spoken(&provider).await.is_empty());
    gateway.stop().await.unwrap();
}
