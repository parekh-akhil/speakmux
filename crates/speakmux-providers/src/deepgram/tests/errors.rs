//! How Deepgram's error answers and send failures become provider errors.

use std::net::TcpListener;
use std::time::Duration;

use serde_json::json;
use speakmux_core::speech::{
    ErrorKind, ProviderContext, ProviderError, SttProvider, SttRequest, http_client_from,
};
use speakmux_core::testkit::{silent, test_context};
use url::Url;

use super::super::provider_at;
use super::{CREDENTIAL, answer, json_answer, stt_request, transcription_error};

/// The error for an answer with `status` in the shape most Deepgram errors
/// have, and the message it carried.
async fn error_for(status: u16) -> ProviderError {
    let body = json!({
        "err_code": "SOME_CODE",
        "err_msg": "Deepgram said no",
        "request_id": "6f2b8d0e-0000-4000-8000-000000000001",
    });
    let error = transcription_error(&json_answer(status, &body)).await;
    assert_eq!(error.status(), Some(status));
    assert_eq!(error.to_string(), "Deepgram said no");
    error
}

#[tokio::test]
async fn a_rejected_key_is_an_auth_error() {
    assert_eq!(error_for(401).await.kind(), ErrorKind::Auth);
}

/// Deepgram answers 403 for a model the project cannot use, and for one it
/// does not have: the request is wrong, and the key still works for others.
#[tokio::test]
async fn a_model_out_of_reach_is_an_invalid_request() {
    assert_eq!(error_for(403).await.kind(), ErrorKind::InvalidRequest);
}

#[tokio::test]
async fn payment_required_and_too_many_requests_are_quota_errors() {
    for status in [402, 429] {
        let error = error_for(status).await;
        assert_eq!(error.kind(), ErrorKind::Quota, "{status}");
        assert!(error.is_retryable());
        assert_eq!(error.retry_after(), None);
    }
}

#[tokio::test]
async fn status_413_is_an_input_too_large_error() {
    assert_eq!(error_for(413).await.kind(), ErrorKind::InputTooLarge);
}

#[tokio::test]
async fn status_400_and_404_are_invalid_request_errors() {
    for status in [400, 404] {
        let kind = error_for(status).await.kind();
        assert_eq!(kind, ErrorKind::InvalidRequest, "{status}");
    }
}

/// Deepgram answers 422 when an upload was cut short: nothing is wrong with
/// the request, so a chain may send it elsewhere.
#[tokio::test]
async fn an_upload_cut_short_and_any_other_status_are_upstream_errors() {
    for (status, retryable) in [(422, false), (408, false), (500, true), (504, true)] {
        let error = error_for(status).await;
        assert_eq!(error.kind(), ErrorKind::Upstream, "{status}");
        assert_eq!(error.is_retryable(), retryable, "{status}");
    }
}

#[tokio::test]
async fn the_message_of_the_other_error_shape_is_read() {
    let body = json!({
        "category": "INVALID_JSON",
        "message": "Invalid JSON submitted.",
        "details": "Json deserialize error",
        "request_id": "6f2b8d0e-0000-4000-8000-000000000001",
    });

    let error = transcription_error(&json_answer(400, &body)).await;

    assert_eq!(error.kind(), ErrorKind::InvalidRequest);
    assert_eq!(error.to_string(), "Invalid JSON submitted.");
}

#[tokio::test]
async fn a_body_without_a_message_gives_the_status() {
    let bodies: [&[u8]; 5] = [
        b"<html><body>Bad gateway</body></html>",
        b"",
        b"{\"err_code\":\"NO_MESSAGE\"}",
        b"{\"err_msg\":42}",
        b"[\"err_msg\"]",
    ];
    for body in bodies {
        let error = transcription_error(&answer(502, &[], body)).await;
        assert_eq!(error.kind(), ErrorKind::Upstream);
        assert_eq!(error.to_string(), "HTTP 502");
    }
}

#[tokio::test]
async fn a_whole_number_retry_after_is_read() {
    let recording = answer(429, &[("retry-after", "7")], b"{}");

    let error = transcription_error(&recording).await;

    assert_eq!(error.kind(), ErrorKind::Quota);
    assert_eq!(error.retry_after(), Some(Duration::from_secs(7)));
}

#[tokio::test]
async fn a_key_echoed_in_an_error_message_is_redacted() {
    let said = format!("Invalid credentials: {CREDENTIAL}.");
    let body = json!({ "err_code": "INVALID_AUTH", "err_msg": said });

    let error = transcription_error(&json_answer(401, &body)).await;

    assert_eq!(error.to_string(), "Invalid credentials: [redacted].");
    assert!(!format!("{error:?}").contains(CREDENTIAL));
}

/// A context whose client gives up after 50 ms.
fn impatient() -> ProviderContext {
    let builder = reqwest::Client::builder().timeout(Duration::from_millis(50));
    ProviderContext::new(
        http_client_from(builder).unwrap(),
        test_context().credential,
    )
}

/// A request whose query holds a key term, which must not show in an error.
fn with_a_term() -> SttRequest {
    SttRequest {
        prompt: Some("Deshmukh".into()),
        ..stt_request()
    }
}

fn assert_reveals_nothing(error: &ProviderError) {
    let shown = format!("{error} {error:?}");
    for private in [CREDENTIAL, "127.0.0.1", "query-secret", "Deshmukh", "http"] {
        assert!(!shown.contains(private), "{shown}");
    }
}

#[tokio::test]
async fn a_request_that_times_out_is_a_timeout_error_that_reveals_nothing() {
    let server = silent().await.delayed(Duration::from_millis(500));
    let mut base_url = server.url();
    base_url.set_query(Some("token=query-secret"));

    let error = provider_at(base_url, impatient())
        .transcribe(with_a_term())
        .await
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::Timeout);
    assert_eq!(error.status(), None);
    assert_reveals_nothing(&error);
}

#[tokio::test]
async fn a_request_that_cannot_connect_is_a_transport_error_that_reveals_nothing() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let base_url = Url::parse(&format!("http://127.0.0.1:{port}/v1?token=query-secret")).unwrap();

    let error = provider_at(base_url, test_context())
        .transcribe(with_a_term())
        .await
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::Transport);
    assert!(error.is_retryable());
    assert_reveals_nothing(&error);
}
