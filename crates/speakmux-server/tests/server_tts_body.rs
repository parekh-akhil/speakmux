//! Every way the body of a speech request can be wrong gets a 4xx in the
//! OpenAI error shape, naming the field at fault, and reaches no provider.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;
mod server_speech;

use std::time::Duration;

use serde_json::{Value, json};
use server_common::{KEY, Running, error_answer};
use server_replay::{gateway, header, secrets};
use server_speech::{SPEECH, say, say_raw, speaking, spoken};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use wiremock::MockServer;

/// The gateway over `provider` with a body limit of 1024 bytes.
async fn start(provider: &MockServer) -> Running {
    Running::start_with(&gateway(&provider.uri(), 1024, ""), &secrets()).await
}

/// A valid request with `field` set to `value`, or left out for `null`.
fn with(field: &str, value: Value) -> Value {
    let mut body = json!({ "model": "speak", "input": "Hi.", "voice": "troy" });
    match value {
        Value::Null => body.as_object_mut().unwrap().remove(field),
        value => body
            .as_object_mut()
            .unwrap()
            .insert(field.to_owned(), value),
    };
    body
}

#[tokio::test]
async fn a_field_missing_of_the_wrong_type_or_out_of_range_names_itself() {
    let provider = speaking(Duration::ZERO).await;
    let gateway = start(&provider).await;
    let cases = [
        ("model", Value::Null, "invalid_request"),
        ("model", json!(7), "invalid_request"),
        ("input", Value::Null, "invalid_request"),
        ("input", json!(" \n\t "), "invalid_request"),
        ("input", json!(["Hi."]), "invalid_request"),
        ("voice", Value::Null, "invalid_request"),
        ("voice", json!(""), "invalid_request"),
        ("voice", json!({ "name": "troy" }), "invalid_request"),
        ("voice", json!({ "id": 7 }), "invalid_request"),
        ("voice", json!({ "id": " " }), "invalid_request"),
        (
            "voice",
            json!({ "id": ["troy"], "name": "troy" }),
            "invalid_request",
        ),
        ("voice", json!({}), "invalid_request"),
        ("voice", json!(["troy"]), "invalid_request"),
        ("voice", json!(7), "invalid_request"),
        ("speed", json!("fast"), "invalid_request"),
        ("speed", json!(0.2), "invalid_request"),
        ("speed", json!(4.5), "invalid_request"),
        ("response_format", json!("zq"), "invalid_request"),
        ("response_format", json!("WAV"), "invalid_request"),
        ("response_format", json!(3), "invalid_request"),
        ("response_format", json!("aac"), "unsupported_format"),
        ("language", json!(true), "invalid_request"),
        ("instructions", json!(1), "invalid_request"),
        ("stream_format", json!("sse"), "invalid_request"),
    ];

    for (field, value, code) in cases {
        let response = say(&gateway, &with(field, value.clone())).await;
        assert_eq!(header(&response, "x-speakmux-attempts").unwrap(), "");
        let body = error_answer(response, 400, code).await;
        assert_eq!(body["error"]["param"], field, "{field} {value}");
        assert_eq!(body["error"]["type"], "invalid_request_error");
        assert!(!body.to_string().contains("zq"), "{body}");
    }
    assert!(spoken(&provider).await.is_empty());
    gateway.stop().await.unwrap();
}

/// A body that is not JSON, not an object, or not sent as JSON gets 400
/// `invalid_request` in the OpenAI shape, never axum's own plain text.
#[tokio::test]
async fn a_body_that_is_not_a_json_object_gets_400() {
    let provider = speaking(Duration::ZERO).await;
    let gateway = start(&provider).await;
    let json_type = Some("application/json");
    let cases: [(&str, Option<&str>); 6] = [
        ("{\"model\": \"speak\", ", json_type),
        ("zq not json", json_type),
        ("[1, 2]", json_type),
        ("\"Hi.\"", json_type),
        (
            "{\"model\": \"speak\", \"input\": \"Hi.\", \"voice\": \"troy\"}",
            Some("text/plain"),
        ),
        (
            "{\"model\": \"speak\", \"input\": \"Hi.\", \"voice\": \"troy\"}",
            None,
        ),
    ];

    for (body, content_type) in cases {
        let response = say_raw(&gateway, body, content_type).await;
        let answer = error_answer(response, 400, "invalid_request").await;
        assert_eq!(answer["error"]["param"], Value::Null, "{body}");
        assert!(!answer.to_string().contains("zq"), "{answer}");
    }
    assert!(spoken(&provider).await.is_empty());
    gateway.stop().await.unwrap();
}

/// A body over `max_request_bytes` gets 413 `input_too_large`, whether it
/// declares its length or not.
#[tokio::test]
async fn a_body_over_the_limit_gets_413_with_and_without_a_length() {
    let provider = speaking(Duration::ZERO).await;
    let gateway = start(&provider).await;
    let long = with("input", json!("a".repeat(2000)));

    let response = say(&gateway, &long).await;
    error_answer(response, 413, "input_too_large").await;

    let (status, body) = chunked(&gateway, &serde_json::to_vec(&long).unwrap()).await;
    assert_eq!(status, 413);
    let body: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(body["error"]["code"], "input_too_large");
    assert!(spoken(&provider).await.is_empty());
    gateway.stop().await.unwrap();
}

/// Sends `body` to the speech endpoint in two chunks, without
/// `Content-Length`. Returns the status and the body of the answer.
async fn chunked(gateway: &Running, body: &[u8]) -> (u16, String) {
    let mut stream = tokio::net::TcpStream::connect(gateway.addr).await.unwrap();
    let head = format!(
        "POST {SPEECH} HTTP/1.1\r\nhost: zq\r\nauthorization: Bearer {KEY}\r\n\
         content-type: application/json\r\ntransfer-encoding: chunked\r\n\
         connection: close\r\n\r\n"
    );
    stream.write_all(head.as_bytes()).await.unwrap();
    let mut sent = Vec::new();
    for chunk in body.chunks(body.len() / 2 + 1) {
        sent.extend(format!("{:x}\r\n", chunk.len()).into_bytes());
        sent.extend_from_slice(chunk);
        sent.extend_from_slice(b"\r\n");
    }
    sent.extend_from_slice(b"0\r\n\r\n");
    // The server may answer and close before it has read everything.
    let _ = stream.write_all(&sent).await;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).await.unwrap();
    let answer = String::from_utf8(answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, body.to_owned())
}
