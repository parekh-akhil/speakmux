//! The conformance kit: recordings on disk and the server that replays them.
#![cfg(feature = "testkit")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io;
use std::path::PathBuf;

use bytes::Bytes;
use reqwest::multipart::{Form, Part};
use speakmux_core::speech::http_client;
use speakmux_core::testkit::{Recording, load, replay, save, silent};

/// An empty directory, inside Cargo's target folder, for one test.
fn scratch(test: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("testkit_recording")
        .join(test);
    match fs::remove_dir_all(&dir) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => panic!("cannot clear {}: {error}", dir.display()),
    }
    dir
}

fn recording(name: &str, status: u16, headers: &[(&str, &str)], body: &[u8]) -> Recording {
    Recording {
        name: name.into(),
        status,
        headers: headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body: Bytes::copy_from_slice(body),
    }
}

#[test]
fn save_then_load_round_trips_a_binary_body() {
    let dir = scratch("round_trip");
    let body: Vec<u8> = (0..=255).chain([0xff, 0xfe, 0x0d, 0x0a, 0x00]).collect();
    let saved = recording(
        "tts_synthesis",
        200,
        &[("content-type", "audio/wav")],
        &body,
    );

    save(&dir, &saved).unwrap();

    assert_eq!(load(&dir, "tts_synthesis").unwrap(), saved);
    assert_eq!(fs::read(dir.join("tts_synthesis.body")).unwrap(), body);
}

#[test]
fn save_keeps_only_the_allowed_response_headers() {
    let dir = scratch("headers");
    let headers = [
        ("Authorization", "Bearer secret-value"),
        ("Set-Cookie", "session=secret-value"),
        ("Retry-After", "7"),
        ("Content-Type", "application/json"),
        ("x-request-id", "req_123"),
        ("X-RateLimit-Remaining-Requests", "14399"),
    ];
    save(&dir, &recording("error_quota", 429, &headers, b"{}")).unwrap();

    let loaded = load(&dir, "error_quota").unwrap();
    let kept: Vec<(&str, &str)> = loaded
        .headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    assert_eq!(
        kept,
        [
            ("retry-after", "7"),
            ("content-type", "application/json"),
            ("x-ratelimit-remaining-requests", "14399"),
        ]
    );
    let stored = fs::read_to_string(dir.join("error_quota.json")).unwrap();
    assert!(!stored.contains("secret-value"), "{stored}");
    assert!(!stored.to_lowercase().contains("cookie"), "{stored}");
}

#[test]
fn save_writes_the_description_next_to_the_body() {
    let dir = scratch("layout");
    save(&dir, &recording("stt_sync", 200, &[], b"{\"text\":\"hi\"}")).unwrap();

    let stored = fs::read_to_string(dir.join("stt_sync.json")).unwrap();
    let description: serde_json::Value = serde_json::from_str(&stored).unwrap();
    assert_eq!(
        description,
        serde_json::json!({
            "name": "stt_sync",
            "status": 200,
            "headers": [],
            "body_file": "stt_sync.body",
        })
    );
    assert!(stored.ends_with("}\n"), "{stored:?}");
    assert!(!stored.contains('\r'), "{stored:?}");
}

#[test]
fn save_rejects_a_name_that_is_not_a_plain_file_stem() {
    let dir = scratch("bad_name");
    for name in ["", "../escape", "a/b", "a\\b", "stt.sync"] {
        let error = save(&dir, &recording(name, 200, &[], b"x")).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{name:?}");
    }
}

#[test]
fn save_rejects_a_status_that_is_not_an_http_status() {
    let dir = scratch("bad_status");
    let error = save(&dir, &recording("stt_sync", 99, &[], b"x")).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
}

#[test]
fn load_of_a_missing_recording_is_not_found() {
    let dir = scratch("missing");
    let error = load(&dir, "stt_sync").unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
}

#[test]
fn load_rejects_a_description_that_is_not_valid() {
    let dir = scratch("invalid");
    fs::create_dir_all(&dir).unwrap();
    let cases = [
        ("not_json", "status: 200"),
        (
            "outside",
            r#"{"name":"outside","status":200,"headers":[],"body_file":"../outside.body"}"#,
        ),
        (
            "bad_status",
            r#"{"name":"bad_status","status":1000,"headers":[],"body_file":"bad_status.body"}"#,
        ),
        (
            "other_name",
            r#"{"name":"renamed","status":200,"headers":[],"body_file":"other_name.body"}"#,
        ),
    ];
    for (name, description) in cases {
        fs::write(dir.join(format!("{name}.json")), description).unwrap();
        fs::write(dir.join(format!("{name}.body")), b"x").unwrap();
        let error = load(&dir, name).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{name}: {error}");
    }
}

#[test]
fn recording_debug_shows_the_body_length_not_the_body() {
    let shown = format!("{:?}", recording("stt_sync", 200, &[], b"spoken-words"));
    assert!(!shown.contains("spoken-words"), "{shown}");
    assert!(shown.contains("12 bytes"), "{shown}");
}

#[tokio::test]
async fn replay_answers_with_the_recorded_status_headers_and_body() {
    let body = [0x52, 0x49, 0x46, 0x46, 0x00, 0xff];
    let headers = [("content-type", "audio/wav"), ("retry-after", "7")];
    let server = replay(&recording("error_quota", 429, &headers, &body)).await;

    let response = http_client()
        .unwrap()
        .post(server.url().join("v1/audio/speech").unwrap())
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 429);
    assert_eq!(response.headers()["content-type"], "audio/wav");
    assert_eq!(response.headers()["retry-after"], "7");
    assert_eq!(response.bytes().await.unwrap().as_ref(), body);
}

#[tokio::test]
async fn replay_remembers_the_last_request_without_header_values() {
    let server = replay(&recording("stt_sync", 200, &[], b"{}")).await;
    assert!(server.last_request().is_none());

    let client = http_client().unwrap();
    client.get(server.url()).send().await.unwrap();
    client
        .post(server.url().join("v1/audio?model=a%20b").unwrap())
        .header("authorization", "Bearer secret-value")
        .body("payload")
        .send()
        .await
        .unwrap();

    let seen = server.last_request().unwrap();
    assert_eq!(seen.method, "POST");
    assert_eq!(seen.path, "/v1/audio");
    assert_eq!(seen.query.as_deref(), Some("model=a%20b"));
    assert!(seen.header_names.contains(&"authorization".to_owned()));
    assert_eq!(seen.body.as_ref(), b"payload");
    let shown = format!("{seen:?}");
    assert!(!shown.contains("secret-value"), "{shown}");
    assert!(!shown.contains("payload"), "{shown}");
    assert!(seen.has_value("a b"));
}

#[tokio::test]
async fn a_silent_server_answers_404_and_remembers_the_request() {
    let server = silent().await;
    assert!(server.last_request().is_none());

    let response = http_client()
        .unwrap()
        .get(server.url())
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 404);
    assert_eq!(server.last_request().unwrap().method, "GET");
}

#[tokio::test]
async fn fields_are_read_from_a_json_body() {
    let server = silent().await;
    let body = serde_json::json!({
        "model": "model-a",
        "speed": 1.25,
        "stream": false,
        "skipped": null,
        "voice": { "id": "ava" },
        "tags": ["x", "y"],
    });
    http_client()
        .unwrap()
        .post(server.url())
        .json(&body)
        .send()
        .await
        .unwrap();

    let seen = server.last_request().unwrap();
    let mut fields = seen.fields();
    fields.sort();
    let expected = [
        ("model", "model-a"),
        ("speed", "1.25"),
        ("stream", "false"),
        ("tags[]", "x"),
        ("tags[]", "y"),
        ("voice.id", "ava"),
    ];
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    assert_eq!(fields, expected);
    assert!(seen.has_value("ava"));
    assert!(!seen.has_value("av"));
    assert!(seen.has_number(1.25));
    assert!(!seen.has_number(1.5));
}

#[tokio::test]
async fn fields_are_read_from_a_multipart_body_without_its_files() {
    let server = silent().await;
    let file = Part::bytes(b"RIFF language en".to_vec())
        .file_name("audio.wav")
        .mime_str("audio/wav")
        .unwrap();
    let form = Form::new()
        .text("model", "model-a")
        .part("file", file)
        .text("language", "en")
        .text("prompt", "two\r\nlines");
    http_client()
        .unwrap()
        .post(server.url())
        .multipart(form)
        .send()
        .await
        .unwrap();

    let seen = server.last_request().unwrap();
    let expected = [
        ("model", "model-a"),
        ("language", "en"),
        ("prompt", "two\r\nlines"),
    ];
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    assert_eq!(seen.fields(), expected);
    assert!(seen.has_value("en"));
    assert!(!seen.has_value("RIFF language en"));
}

#[tokio::test]
async fn fields_are_read_from_a_form_body_and_the_query() {
    let server = silent().await;
    http_client()
        .unwrap()
        .post(server.url().join("listen?language=en").unwrap())
        .header("content-type", "application/x-www-form-urlencoded")
        .body("prompt=hello+there&speed=1.5")
        .send()
        .await
        .unwrap();

    let seen = server.last_request().unwrap();
    let expected = [
        ("language", "en"),
        ("prompt", "hello there"),
        ("speed", "1.5"),
    ];
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    assert_eq!(seen.fields(), expected);
    assert!(seen.has_number(1.5));
}

#[tokio::test]
async fn a_binary_body_has_no_fields() {
    let server = silent().await;
    http_client()
        .unwrap()
        .post(server.url())
        .body(vec![0xff, 0x00, 0x3d, 0xfe])
        .send()
        .await
        .unwrap();

    assert!(server.last_request().unwrap().fields().is_empty());
}
