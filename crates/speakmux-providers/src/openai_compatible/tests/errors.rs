//! How provider answers and send failures become provider errors.

use std::net::TcpListener;
use std::time::Duration;

use serde_json::json;
use speakmux_core::speech::{
    ErrorKind, ProviderContext, ProviderError, SttProvider, TtsProvider, http_client_from,
};
use speakmux_core::testkit::{silent, test_context};
use url::Url;

use super::super::error::redact;
use super::super::{OpenAiCompatible, VendorOptions};
use super::{answer, json_answer, stt_request, transcription_error, tts_request};

/// The placeholder credential of the kit's test context.
const CREDENTIAL: &str = "speakmux-test-credential";

/// The error for a JSON error answer with this status, and the message the
/// answer carried.
async fn error_for(status: u16) -> ProviderError {
    let body = json!({ "error": { "message": "the provider said no", "type": "some_error" } });
    let error = transcription_error(&json_answer(status, &body)).await;
    assert_eq!(error.status(), Some(status));
    assert_eq!(error.to_string(), "the provider said no");
    error
}

#[tokio::test]
async fn status_401_is_an_auth_error() {
    assert_eq!(error_for(401).await.kind(), ErrorKind::Auth);
}

#[tokio::test]
async fn status_403_is_an_auth_error() {
    assert_eq!(error_for(403).await.kind(), ErrorKind::Auth);
}

#[tokio::test]
async fn status_402_is_a_quota_error() {
    let error = error_for(402).await;
    assert_eq!(error.kind(), ErrorKind::Quota);
    assert!(error.is_retryable());
}

#[tokio::test]
async fn status_429_is_a_quota_error() {
    let error = error_for(429).await;
    assert_eq!(error.kind(), ErrorKind::Quota);
    assert_eq!(error.retry_after(), None);
}

#[tokio::test]
async fn status_413_is_an_input_too_large_error() {
    assert_eq!(error_for(413).await.kind(), ErrorKind::InputTooLarge);
}

#[tokio::test]
async fn status_400_is_an_invalid_request_error() {
    assert_eq!(error_for(400).await.kind(), ErrorKind::InvalidRequest);
}

#[tokio::test]
async fn status_404_is_an_invalid_request_error() {
    assert_eq!(error_for(404).await.kind(), ErrorKind::InvalidRequest);
}

#[tokio::test]
async fn status_422_is_an_invalid_request_error() {
    assert_eq!(error_for(422).await.kind(), ErrorKind::InvalidRequest);
}

#[tokio::test]
async fn any_other_failure_status_is_an_upstream_error() {
    for (status, retryable) in [(409, false), (418, false), (500, true), (503, true)] {
        let error = error_for(status).await;
        assert_eq!(error.kind(), ErrorKind::Upstream, "{status}");
        assert_eq!(error.is_retryable(), retryable, "{status}");
    }
}

#[tokio::test]
async fn a_whole_number_retry_after_is_read_for_429_and_402() {
    for status in [429, 402] {
        let recording = answer(status, &[("retry-after", "7")], b"{}");
        let error = transcription_error(&recording).await;
        assert_eq!(error.kind(), ErrorKind::Quota);
        assert_eq!(error.retry_after(), Some(Duration::from_secs(7)));
    }
}

#[tokio::test]
async fn a_whole_number_retry_after_is_kept_on_any_error_status() {
    for (status, kind) in [
        (503, ErrorKind::Upstream),
        (500, ErrorKind::Upstream),
        (400, ErrorKind::InvalidRequest),
    ] {
        let recording = answer(status, &[("retry-after", "30")], b"{}");
        let error = transcription_error(&recording).await;
        assert_eq!(error.kind(), kind, "{status}");
        assert_eq!(
            error.retry_after(),
            Some(Duration::from_secs(30)),
            "{status}"
        );
    }
}

#[tokio::test]
async fn an_error_status_without_retry_after_has_no_wait() {
    let error = transcription_error(&answer(503, &[], b"{}")).await;
    assert_eq!(error.kind(), ErrorKind::Upstream);
    assert_eq!(error.retry_after(), None);
}

#[tokio::test]
async fn a_retry_after_that_is_not_a_whole_number_is_left_out() {
    let values = ["soon", "1.5", "-3", "", "Wed, 21 Oct 2026 07:28:00 GMT"];
    for value in values {
        let recording = answer(429, &[("retry-after", value)], b"{}");
        let error = transcription_error(&recording).await;
        assert_eq!(error.kind(), ErrorKind::Quota, "{value}");
        assert_eq!(error.retry_after(), None, "{value}");
    }
}

#[tokio::test]
async fn an_error_body_that_is_not_json_is_an_upstream_error_with_the_status() {
    let bodies: [&[u8]; 4] = [
        b"<html><body>Bad gateway</body></html>",
        b"",
        b"{\"detail\":\"no error object\"}",
        b"{\"error\":\"a string, not an object\"}",
    ];
    for body in bodies {
        let recording = answer(502, &[("content-type", "text/html")], body);
        let error = transcription_error(&recording).await;
        assert_eq!(error.kind(), ErrorKind::Upstream);
        assert_eq!(error.status(), Some(502));
        assert_eq!(error.to_string(), "HTTP 502");
        assert!(error.is_retryable());
    }
}

#[tokio::test]
async fn a_status_keeps_its_kind_when_the_body_is_not_json() {
    let error = transcription_error(&answer(401, &[], b"Unauthorized")).await;
    assert_eq!(error.kind(), ErrorKind::Auth);
    assert_eq!(error.to_string(), "HTTP 401");
}

#[tokio::test]
async fn a_credential_echoed_in_an_error_message_is_redacted() {
    let said = format!("Incorrect API key provided: {CREDENTIAL}. Check {CREDENTIAL}.");
    let body = json!({ "error": { "message": said } });

    let error = transcription_error(&json_answer(401, &body)).await;

    assert_eq!(
        error.to_string(),
        "Incorrect API key provided: [redacted]. Check [redacted]."
    );
    assert!(!format!("{error:?}").contains(CREDENTIAL));
}

#[test]
fn redaction_leaves_a_message_alone_when_the_credential_is_empty() {
    assert_eq!(redact("no such model", ""), "no such model");
    assert_eq!(redact("key abc rejected", "abc"), "key [redacted] rejected");
}

/// A context whose client gives up after 50 ms.
fn impatient() -> ProviderContext {
    let builder = reqwest::Client::builder().timeout(Duration::from_millis(50));
    ProviderContext::new(
        http_client_from(builder).unwrap(),
        test_context().credential,
    )
}

fn assert_reveals_nothing(error: &ProviderError) {
    let shown = format!("{error} {error:?}");
    for private in [CREDENTIAL, "127.0.0.1", "query-secret", "http"] {
        assert!(!shown.contains(private), "{shown}");
    }
}

#[tokio::test]
async fn a_request_that_times_out_is_a_retryable_timeout_error() {
    let server = silent().await.delayed(Duration::from_millis(500));
    let mut base_url = server.url();
    base_url.set_query(Some("token=query-secret"));
    let provider = OpenAiCompatible::new(base_url, impatient(), VendorOptions::default());

    let heard = provider.transcribe(stt_request()).await.unwrap_err();
    let spoken = provider.synthesize(tts_request()).await.unwrap_err();

    for error in [heard, spoken] {
        assert_eq!(error.kind(), ErrorKind::Timeout);
        assert!(error.is_retryable());
        assert_eq!(error.status(), None);
        assert_reveals_nothing(&error);
    }
}

#[tokio::test]
async fn a_request_that_cannot_connect_is_a_retryable_transport_error() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let base_url = Url::parse(&format!("http://127.0.0.1:{port}/v1?token=query-secret")).unwrap();
    let provider = OpenAiCompatible::new(base_url, test_context(), VendorOptions::default());

    let heard = provider.transcribe(stt_request()).await.unwrap_err();
    let spoken = provider.synthesize(tts_request()).await.unwrap_err();

    for error in [heard, spoken] {
        assert_eq!(error.kind(), ErrorKind::Transport);
        assert!(error.is_retryable());
        assert_eq!(error.status(), None);
        assert_reveals_nothing(&error);
    }
}
