//! The credential's header, the errors of a failed send, `retry-after` and
//! redaction, as every HTTP adapter uses them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::TcpListener;
use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderValue, RETRY_AFTER};
use speakmux_core::speech::{ErrorKind, Refusal, http_client, http_client_from};

use super::{from_send, header_value, redact, retry_after};

#[test]
fn the_value_is_the_prefix_and_the_credential_and_is_sensitive() {
    for (prefix, expected) in [
        ("Bearer ", "Bearer key-abc.123_XYZ"),
        ("Token ", "Token key-abc.123_XYZ"),
        ("", "key-abc.123_XYZ"),
    ] {
        let value = header_value(prefix, "key-abc.123_XYZ").unwrap();

        assert_eq!(value.as_bytes(), expected.as_bytes(), "{prefix:?}");
        assert!(value.is_sensitive(), "{prefix:?}");
        assert!(!format!("{value:?}").contains("key-abc"), "{prefix:?}");
    }
}

#[test]
fn an_empty_credential_is_refused_with_a_fixed_auth_message() {
    for prefix in ["Bearer ", "Token ", ""] {
        let error = header_value(prefix, "").unwrap_err();

        assert_eq!(error.kind(), ErrorKind::Auth, "{prefix:?}");
        assert_eq!(
            error.refusal(),
            Some(Refusal::Other(
                "no credential is set for this provider, so nothing was sent"
            )),
            "{prefix:?}"
        );
    }
}

#[test]
fn a_credential_that_cannot_be_a_header_is_refused_without_repeating_it() {
    for unusable in [
        "zqx1\nzqx2",
        "zqx1\rzqx2",
        "zqx1\u{0}zqx2",
        "zqx1\u{7f}zqx2",
    ] {
        for prefix in ["Bearer ", "Token ", ""] {
            let error = header_value(prefix, unusable).unwrap_err();

            assert_eq!(error.kind(), ErrorKind::Auth, "{unusable:?}");
            assert!(error.refusal().is_some(), "{unusable:?}");
            assert!(
                !format!("{error} {error:?}").contains("zqx"),
                "{unusable:?}"
            );
        }
    }
}

fn headers_with_retry_after(value: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(RETRY_AFTER, HeaderValue::from_str(value).unwrap());
    headers
}

#[test]
fn a_whole_number_of_seconds_is_a_wait() {
    for (said, seconds) in [("7", 7), (" 30 ", 30), ("0", 0)] {
        let wait = retry_after(&headers_with_retry_after(said));

        assert_eq!(wait, Some(Duration::from_secs(seconds)), "{said:?}");
    }
}

#[test]
fn anything_else_is_no_wait() {
    for said in ["1.5", "-3", "soon", "Wed, 21 Oct 2026 07:28:00 GMT", ""] {
        assert_eq!(
            retry_after(&headers_with_retry_after(said)),
            None,
            "{said:?}"
        );
    }
    assert_eq!(retry_after(&HeaderMap::new()), None);
}

#[test]
fn every_occurrence_of_the_credential_is_redacted() {
    assert_eq!(
        redact("key abc rejected; abc again", "abc"),
        "key [redacted] rejected; [redacted] again"
    );
    assert_eq!(redact("no such model", ""), "no such model");
    assert_eq!(redact("no such model", "abc"), "no such model");
}

/// A port on 127.0.0.1 that nothing listens on once this returns.
fn closed_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

#[tokio::test]
async fn a_refused_connection_is_a_transport_error_that_names_no_url() {
    let url = format!(
        "http://127.0.0.1:{}/v1/listen?keyterm=secret-term",
        closed_port()
    );

    let failure = http_client().unwrap().get(&url).send().await.unwrap_err();
    let error = from_send(&failure);

    assert_eq!(error.kind(), ErrorKind::Transport);
    assert_eq!(error.to_string(), "could not connect to the provider");
    let shown = format!("{error} {error:?}");
    for private in ["127.0.0.1", "secret-term", "listen", "http"] {
        assert!(!shown.contains(private), "{private}");
    }
}

#[tokio::test]
async fn a_request_that_takes_too_long_is_a_timeout_error() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!(
        "http://{}/v1/speak?model=secret-model",
        listener.local_addr().unwrap()
    );
    let client =
        http_client_from(reqwest::Client::builder().timeout(Duration::from_millis(50))).unwrap();

    let failure = client.get(&url).send().await.unwrap_err();
    let error = from_send(&failure);

    assert_eq!(error.kind(), ErrorKind::Timeout);
    assert_eq!(error.to_string(), "the request to the provider timed out");
    assert!(!format!("{error:?}").contains("secret-model"));
    drop(listener);
}
