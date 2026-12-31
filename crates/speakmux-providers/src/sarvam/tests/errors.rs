//! Errors: the kind each status is read as, the message, and the test of a
//! key.

use std::time::Duration;

use serde_json::json;
use speakmux_core::speech::{ErrorKind, ProviderError, SttProvider as _};
use speakmux_core::testkit::{Recording, replay, test_context};

use super::{answer, json_answer, provider, short_case};

/// An error answer in Sarvam's shape.
fn refused(status: u16, code: &str, message: &str) -> Recording {
    let body = json!({ "error": { "message": message, "code": code, "request_id": "0000" } });
    json_answer(status, &body)
}

/// The error a transcription gets when the server gives `recording`.
async fn error_of(recording: &Recording) -> ProviderError {
    let server = replay(recording).await;
    let request = short_case().request();
    provider(&server).transcribe(request).await.unwrap_err()
}

#[tokio::test]
async fn each_status_of_the_errors_page_has_its_kind() {
    for (status, code, kind) in [
        (400, "invalid_request_error", ErrorKind::InvalidRequest),
        (402, "insufficient_quota_error", ErrorKind::Quota),
        (403, "invalid_api_key_error", ErrorKind::Auth),
        (404, "not_found_error", ErrorKind::InvalidRequest),
        (413, "invalid_request_error", ErrorKind::InputTooLarge),
        (422, "unprocessable_entity_error", ErrorKind::InvalidRequest),
        (429, "rate_limit_exceeded_error", ErrorKind::Quota),
        (500, "internal_server_error", ErrorKind::Upstream),
        (502, "model_call_failed", ErrorKind::Upstream),
        (503, "model_overloaded", ErrorKind::Upstream),
    ] {
        let error = error_of(&refused(status, code, "said")).await;
        assert_eq!((error.kind(), error.status()), (kind, Some(status)));
        assert_eq!(error.to_string(), "said");
    }
}

#[tokio::test]
async fn a_body_of_another_shape_gives_the_status_and_a_wait_is_kept() {
    let mut busy = answer(429, "text/html", b"<html>slow down</html>");
    busy.headers
        .push(("retry-after".to_owned(), "7".to_owned()));
    let error = error_of(&busy).await;
    assert_eq!(error.to_string(), "HTTP 429");
    assert_eq!(error.retry_after(), Some(Duration::from_secs(7)));
}

#[tokio::test]
async fn a_key_repeated_in_a_message_is_redacted() {
    let key = test_context().credential.expose().to_owned();
    let body = refused(403, "invalid_api_key_error", &format!("bad key {key}"));
    let message = error_of(&body).await.to_string();
    assert!(!message.contains(&key), "{message}");
}

#[tokio::test]
async fn a_key_is_tested_with_the_list_of_dictionaries() {
    let works = replay(&json_answer(200, &json!({ "dictionaries": [] }))).await;
    let check = provider(&works).check_key().await.unwrap();
    assert!(check.models.is_none());
    let seen = works.last_request().unwrap();
    assert_eq!(seen.method, "GET");
    assert!(
        seen.path
            .ends_with("/text-to-speech/pronunciation-dictionary")
    );

    let rejected = replay(&refused(403, "invalid_api_key_error", "no")).await;
    let error = provider(&rejected).check_key().await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Auth);
}
