//! How Gemini's error answers and send failures become provider errors.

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

/// The error for an answer with `status` in the Interactions endpoint's
/// shape, with `code`, and the message it carried.
async fn error_for(status: u16, code: &str) -> ProviderError {
    let body = json!({ "error": { "code": code, "message": "Google said no" } });
    let error = transcription_error(&json_answer(status, &body)).await;
    assert_eq!(error.status(), Some(status));
    assert_eq!(error.to_string(), "Google said no");
    error
}

#[tokio::test]
async fn a_rejected_key_or_a_denied_permission_is_an_auth_error() {
    for (status, code) in [(401, "authentication"), (403, "permission_denied")] {
        assert_eq!(
            error_for(status, code).await.kind(),
            ErrorKind::Auth,
            "{status}"
        );
    }
}

/// The older endpoint answered a wrong key with 400 and the reason
/// `API_KEY_INVALID`. The chain must set the key aside, not the request.
#[tokio::test]
async fn the_older_form_of_a_wrong_key_is_an_auth_error_too() {
    let body = json!({ "error": {
        "code": 400,
        "message": "API key not valid. Please pass a valid API key.",
        "status": "INVALID_ARGUMENT",
        "details": [{
            "@type": "type.googleapis.com/google.rpc.ErrorInfo",
            "reason": "API_KEY_INVALID",
            "domain": "googleapis.com",
        }],
    } });

    let error = transcription_error(&json_answer(400, &body)).await;

    assert_eq!(error.kind(), ErrorKind::Auth);
    assert_eq!(
        error.to_string(),
        "API key not valid. Please pass a valid API key."
    );
}

/// The answer a key that does not exist got from the Interactions endpoint on
/// 2026-12-19: the older form inside a JSON array of one element.
#[tokio::test]
async fn a_wrong_key_inside_an_array_is_an_auth_error() {
    let body = json!([{ "error": {
        "code": 400,
        "message": "API key not valid. Please pass a valid API key.",
        "status": "INVALID_ARGUMENT",
        "details": [
            {
                "@type": "type.googleapis.com/google.rpc.ErrorInfo",
                "reason": "API_KEY_INVALID",
                "domain": "googleapis.com",
                "metadata": { "service": "generativelanguage.googleapis.com" },
            },
            {
                "@type": "type.googleapis.com/google.rpc.LocalizedMessage",
                "locale": "en-US",
                "message": "API key not valid. Please pass a valid API key.",
            },
        ],
    } }]);

    let error = transcription_error(&json_answer(400, &body)).await;

    assert_eq!(error.kind(), ErrorKind::Auth);
    assert_eq!(
        error.to_string(),
        "API key not valid. Please pass a valid API key."
    );
}

/// An array of more than one element is not read as an error object.
#[tokio::test]
async fn an_array_of_two_errors_is_not_read() {
    let one = json!({ "error": { "code": "authentication", "message": "no" } });
    let body = json!([one.clone(), one]);

    let error = transcription_error(&json_answer(400, &body)).await;

    assert_eq!(error.kind(), ErrorKind::InvalidRequest);
    assert_eq!(error.to_string(), "HTTP 400");
}

#[tokio::test]
async fn payment_required_and_each_rate_limit_are_quota_errors() {
    let cases = [
        (402, "payment_required"),
        (429, "rate_limit_exceeded"),
        (429, "quota_exceeded"),
        (429, "too_many_requests"),
    ];
    for (status, code) in cases {
        let error = error_for(status, code).await;
        assert_eq!(error.kind(), ErrorKind::Quota, "{code}");
        assert!(error.is_retryable());
        assert_eq!(error.retry_after(), None);
    }
}

/// Google answers 400 `failed_precondition` when the free tier is not
/// offered in the caller's region or the project needs billing: the key's
/// account cannot be served, so the chain must move on, as for a 402.
#[tokio::test]
async fn a_failed_precondition_is_a_quota_error_in_either_shape() {
    assert_eq!(
        error_for(400, "failed_precondition").await.kind(),
        ErrorKind::Quota
    );
    let older = json!({ "error": {
        "code": 400,
        "message": "User location is not supported for the API use.",
        "status": "FAILED_PRECONDITION",
    } });
    let error = transcription_error(&json_answer(400, &older)).await;
    assert_eq!(error.kind(), ErrorKind::Quota);
    assert_eq!(error.retry_after(), None);
}

#[tokio::test]
async fn status_413_is_an_input_too_large_error() {
    assert_eq!(
        error_for(413, "request_too_large").await.kind(),
        ErrorKind::InputTooLarge
    );
}

#[tokio::test]
async fn other_400s_404_and_422_are_invalid_request_errors() {
    let cases = [
        (400, "invalid_request"),
        (400, "parameter_unknown"),
        (404, "not_found"),
        (404, "model_not_found"),
        (422, "unprocessable_entity"),
    ];
    for (status, code) in cases {
        let kind = error_for(status, code).await.kind();
        assert_eq!(kind, ErrorKind::InvalidRequest, "{code}");
    }
}

#[tokio::test]
async fn server_errors_and_any_other_status_are_upstream_errors() {
    let cases = [
        (500, "api_error", true),
        (503, "service_unavailable", true),
        (504, "deadline_exceeded", true),
        (409, "aborted", false),
        (416, "out_of_range", false),
    ];
    for (status, code, retryable) in cases {
        let error = error_for(status, code).await;
        assert_eq!(error.kind(), ErrorKind::Upstream, "{code}");
        assert_eq!(error.is_retryable(), retryable, "{code}");
    }
}

#[tokio::test]
async fn a_body_without_a_message_gives_the_status() {
    let bodies: [&[u8]; 6] = [
        b"<html><body>Bad gateway</body></html>",
        b"",
        b"{\"error\":{\"code\":\"api_error\"}}",
        b"{\"error\":{\"message\":42}}",
        b"{\"message\":\"not inside error\"}",
        b"[\"error\"]",
    ];
    for body in bodies {
        let error = transcription_error(&answer(502, &[], body)).await;
        assert_eq!(error.kind(), ErrorKind::Upstream);
        assert_eq!(error.to_string(), "HTTP 502");
    }
}

#[tokio::test]
async fn a_400_that_names_the_reason_elsewhere_is_still_an_invalid_request() {
    let body = json!({ "error": {
        "code": "invalid_request",
        "message": "API_KEY_INVALID is not a voice",
        "details": [{ "reason": "SOMETHING_ELSE" }],
    } });

    let error = transcription_error(&json_answer(400, &body)).await;

    assert_eq!(error.kind(), ErrorKind::InvalidRequest);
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
    let said = format!("API key {CREDENTIAL} not valid.");
    let body = json!({ "error": { "code": "authentication", "message": said } });

    let error = transcription_error(&json_answer(401, &body)).await;

    assert_eq!(error.to_string(), "API key [redacted] not valid.");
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

/// A request with a prompt and a language, neither of which may show in an
/// error.
fn with_a_term() -> SttRequest {
    SttRequest {
        prompt: Some("Deshmukh".into()),
        language: Some("gu".into()),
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
