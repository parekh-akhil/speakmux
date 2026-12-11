//! The conformance kit: recordings on disk, and the fields the replay server
//! reads out of a request.
#![cfg(feature = "testkit")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io;
use std::path::PathBuf;

use bytes::Bytes;
use reqwest::multipart::{Form, Part};
use speakmux_core::speech::{Credential, http_client};
use speakmux_core::testkit::{Recording, load, save, silent};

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
        note: None,
    }
}

/// A secret that no recording in these tests holds.
fn absent() -> Credential {
    Credential::new("a-secret-nothing-holds".to_owned())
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

    save(&dir, &saved, &absent()).unwrap();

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
    save(
        &dir,
        &recording("error_quota", 429, &headers, b"{}"),
        &absent(),
    )
    .unwrap();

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
    let saved = recording("stt_sync", 200, &[], b"{\"text\":\"hi\"}");
    save(&dir, &saved, &absent()).unwrap();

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
        let error = save(&dir, &recording(name, 200, &[], b"x"), &absent()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{name:?}");
    }
}

#[test]
fn save_rejects_a_status_that_is_not_an_http_status() {
    let dir = scratch("bad_status");
    let error = save(&dir, &recording("stt_sync", 99, &[], b"x"), &absent()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
}

#[test]
fn a_note_is_stored_and_read_back() {
    let dir = scratch("note");
    let saved = Recording {
        note: Some("Built from the documented shape, not captured.".into()),
        ..recording("error_quota", 429, &[], b"{}")
    };

    save(&dir, &saved, &absent()).unwrap();

    assert_eq!(load(&dir, "error_quota").unwrap(), saved);
    let stored = fs::read_to_string(dir.join("error_quota.json")).unwrap();
    let description: serde_json::Value = serde_json::from_str(&stored).unwrap();
    assert_eq!(
        description["note"],
        "Built from the documented shape, not captured."
    );
}

#[test]
fn a_description_without_a_note_still_loads() {
    let dir = scratch("no_note");
    fs::create_dir_all(&dir).unwrap();
    let description =
        r#"{"name":"stt_sync","status":200,"headers":[],"body_file":"stt_sync.body"}"#;
    fs::write(dir.join("stt_sync.json"), description).unwrap();
    fs::write(dir.join("stt_sync.body"), b"x").unwrap();

    assert_eq!(
        load(&dir, "stt_sync").unwrap(),
        recording("stt_sync", 200, &[], b"x")
    );
}

#[test]
fn save_refuses_a_recording_that_holds_the_secret() {
    let secret = Credential::new("sk-live-0123456789".to_owned());
    let in_body = recording("in_body", 401, &[], b"{\"key\":\"sk-live-0123456789\"}");
    let in_header = recording(
        "in_header",
        200,
        &[("X-RateLimit-Key", "for sk-live-0123456789")],
        b"{}",
    );
    let in_note = Recording {
        note: Some("made with sk-live-0123456789".into()),
        ..recording("in_note", 200, &[], b"{}")
    };

    for (leaky, place) in [(in_body, "body"), (in_header, "header"), (in_note, "note")] {
        let dir = scratch(&leaky.name);
        let error = save(&dir, &leaky, &secret).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{place}");
        let message = error.to_string();
        assert!(message.contains(place), "{message}");
        assert!(message.contains(&leaky.name), "{message}");
        assert!(!message.contains("sk-live"), "{message}");
        assert!(!dir.exists(), "{place}: something was written");
    }
}

#[test]
fn save_refuses_the_trimmed_secret_when_the_credential_was_given_padded() {
    let dir = scratch("padded_secret");
    let secret = Credential::new("  sk-live-0123456789\n".to_owned());
    let echoed = recording("error_auth", 401, &[], b"bad key sk-live-0123456789.");

    let error = save(&dir, &echoed, &secret).unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert!(!error.to_string().contains("sk-live"), "{error}");
    assert!(!dir.exists());
}

#[test]
fn save_ignores_the_secret_in_a_header_it_does_not_keep() {
    let dir = scratch("dropped_header");
    let secret = Credential::new("sk-live-0123456789".to_owned());
    let headers = [("Authorization", "Bearer sk-live-0123456789")];

    save(&dir, &recording("stt_sync", 200, &headers, b"{}"), &secret).unwrap();

    assert!(load(&dir, "stt_sync").unwrap().headers.is_empty());
}

#[test]
fn save_refuses_an_empty_secret() {
    let dir = scratch("empty_secret");
    let saved = recording("stt_sync", 200, &[], b"{}");

    let error = save(&dir, &saved, &Credential::new(String::new())).unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    assert!(!dir.exists());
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
