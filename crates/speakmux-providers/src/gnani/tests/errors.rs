//! Errors: each of Gnani's six body shapes, the kind each status and code
//! is read as, and the test of a key.

use serde_json::{Value, json};
use speakmux_core::speech::ErrorKind;
use speakmux_core::testkit::{replay, test_context};

use super::super::KEY_WORKS;
use super::{answer, documented_quota, json_answer, provider, transcription_error};

/// The kind and message of the error for `status` and `body`.
async fn read(status: u16, body: &Value) -> (ErrorKind, String) {
    let error = transcription_error(&json_answer(status, body)).await;
    assert_eq!(error.status(), Some(status));
    (error.kind(), error.to_string())
}

#[tokio::test]
async fn the_gateway_shape_is_read_for_keys_and_limits() {
    for (status, code, kind) in [
        (401, "MISSING_API_KEY", ErrorKind::Auth),
        (401, "INVALID_API_KEY", ErrorKind::Auth),
        (403, "SCOPE_NOT_ALLOWED", ErrorKind::Auth),
        (429, "RATE_LIMITED", ErrorKind::Quota),
    ] {
        let body =
            json!({ "detail": { "error_code": code, "message": "said", "status_code": status } });
        assert_eq!(read(status, &body).await, (kind, "said".to_owned()));
    }
}

#[tokio::test]
async fn the_envelope_of_a_400_is_read_by_its_type() {
    for (code, kind) in [
        ("MAX_AUDIO_DURATION_EXCEEDED", ErrorKind::InputTooLarge),
        ("UNSUPPORTED_AUDIO_FORMAT", ErrorKind::UnsupportedFormat),
        ("AUDIO_CONVERSION_ERROR", ErrorKind::UnsupportedFormat),
        ("INVALID_LANGUAGE_CODE", ErrorKind::UnsupportedLanguage),
        ("MODEL_UNSUPPORTED_LANGUAGE", ErrorKind::UnsupportedLanguage),
        ("INVALID_CONTEXT", ErrorKind::InvalidRequest),
        ("EMPTY_AUDIO", ErrorKind::InvalidRequest),
    ] {
        let body = json!({ "success": false, "error": { "type": code, "message": "said" } });
        assert_eq!(read(400, &body).await, (kind, "said".to_owned()), "{code}");
    }
}

#[tokio::test]
async fn the_other_shapes_give_their_message() {
    let validation = json!({ "detail": [
        { "type": "missing", "loc": ["body", "language_code"], "msg": "Field required" },
        { "type": "missing", "loc": ["body", "audio_file"], "msg": "File required" },
    ]});
    assert_eq!(
        read(422, &validation).await,
        (
            ErrorKind::InvalidRequest,
            "Field required; File required".to_owned()
        )
    );
    let timeout =
        json!({ "error": "Gateway Timeout", "code": "UPSTREAM_TIMEOUT", "message": "late" });
    assert_eq!(
        read(504, &timeout).await,
        (ErrorKind::Upstream, "late".to_owned())
    );
    let flat = json!({ "success": false, "message": "bad voice", "status_code": 400 });
    assert_eq!(
        read(400, &flat).await,
        (ErrorKind::InvalidRequest, "bad voice".to_owned())
    );
    let batch = json!({ "error": "FILE_TOO_LARGE", "message": "too big" });
    assert_eq!(
        read(400, &batch).await,
        (ErrorKind::InvalidRequest, "too big".to_owned())
    );
}

#[tokio::test]
async fn no_credit_is_quota_whatever_the_body() {
    let error = transcription_error(&answer(402, &[], b"<html>pay</html>")).await;
    assert_eq!(error.kind(), ErrorKind::Quota);
    assert_eq!(error.to_string(), "HTTP 402");
    for status in [500, 503] {
        let error = transcription_error(&answer(status, &[], b"")).await;
        assert_eq!(error.kind(), ErrorKind::Upstream, "{status}");
    }
}

#[tokio::test]
async fn the_documented_quota_answer_is_quota_with_no_wait() {
    let error = transcription_error(&documented_quota()).await;
    assert_eq!(error.kind(), ErrorKind::Quota);
    assert_eq!(error.retry_after(), None);
    let waited = transcription_error(&answer(429, &[("retry-after", "7")], b"{}")).await;
    assert_eq!(
        waited.retry_after(),
        Some(std::time::Duration::from_secs(7))
    );
}

#[tokio::test]
async fn a_key_repeated_in_a_message_is_redacted() {
    let key = test_context().credential.expose().to_owned();
    let body = json!({ "detail": { "error_code": "INVALID_API_KEY", "message": format!("bad key {key}") } });
    let (_, message) = read(401, &body).await;
    assert!(!message.contains(&key), "{message}");
}

#[tokio::test]
async fn a_key_test_reads_422_as_working_and_401_as_rejected() {
    assert_eq!(KEY_WORKS, 422);
    let works = replay(&json_answer(
        422,
        &json!({ "detail": [{ "type": "missing", "loc": ["body", "audio_file"], "msg": "Field required" }] }),
    ))
    .await;
    let check = provider(&works).check_key().await.unwrap();
    assert!(check.models.is_none());
    let seen = works.last_request().unwrap();
    assert!(seen.path.ends_with("/stt/v3"));
    assert!(seen.header_names.contains(&"x-api-key-id".to_owned()));

    let rejected = replay(&json_answer(
        401,
        &json!({ "detail": { "error_code": "INVALID_API_KEY", "message": "no", "status_code": 401 } }),
    ))
    .await;
    let error = provider(&rejected).check_key().await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Auth);

    let busy = replay(&documented_quota()).await;
    let error = provider(&busy).check_key().await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Quota);
}
