//! The provider error: gateway codes, retry rules and its text.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use speakmux_core::speech::{ErrorKind, ProviderError};

fn error(kind: ErrorKind) -> ProviderError {
    ProviderError::new(kind, "upstream said no")
}

#[test]
fn every_kind_maps_to_its_gateway_code() {
    let table = [
        (ErrorKind::Auth, "provider_auth"),
        (ErrorKind::Quota, "provider_quota"),
        (ErrorKind::Timeout, "provider_timeout"),
        (ErrorKind::Transport, "provider_error"),
        (ErrorKind::UnsupportedCapability, "unsupported_capability"),
        (ErrorKind::UnsupportedLanguage, "unsupported_language"),
        (ErrorKind::UnsupportedFormat, "unsupported_format"),
        (ErrorKind::InputTooLarge, "input_too_large"),
        (ErrorKind::InvalidRequest, "invalid_request"),
        (ErrorKind::InvalidResponse, "provider_error"),
        (ErrorKind::Upstream, "provider_error"),
    ];
    for (kind, code) in table {
        assert_eq!(error(kind).code(), code, "{kind:?}");
    }
}

#[test]
fn only_transient_kinds_are_retryable() {
    let table = [
        (ErrorKind::Auth, false),
        (ErrorKind::Quota, true),
        (ErrorKind::Timeout, true),
        (ErrorKind::Transport, true),
        (ErrorKind::UnsupportedCapability, false),
        (ErrorKind::UnsupportedLanguage, false),
        (ErrorKind::UnsupportedFormat, false),
        (ErrorKind::InputTooLarge, false),
        (ErrorKind::InvalidRequest, false),
        (ErrorKind::InvalidResponse, false),
        (ErrorKind::Upstream, false),
    ];
    for (kind, retryable) in table {
        assert_eq!(error(kind).is_retryable(), retryable, "{kind:?}");
    }
}

#[test]
fn upstream_is_retryable_only_from_status_500() {
    let upstream = error(ErrorKind::Upstream);
    assert!(!upstream.is_retryable());
    assert!(!upstream.clone().with_status(400).is_retryable());
    assert!(!upstream.clone().with_status(499).is_retryable());
    assert!(upstream.clone().with_status(500).is_retryable());
    assert!(upstream.with_status(503).is_retryable());
}

#[test]
fn status_does_not_make_other_kinds_retryable() {
    assert!(!error(ErrorKind::Auth).with_status(503).is_retryable());
    assert!(
        !error(ErrorKind::InvalidResponse)
            .with_status(502)
            .is_retryable()
    );
}

#[test]
fn builders_set_status_and_retry_after() {
    let bare = error(ErrorKind::Quota);
    assert_eq!(bare.kind(), ErrorKind::Quota);
    assert_eq!(bare.status(), None);
    assert_eq!(bare.retry_after(), None);

    let full = bare
        .with_status(429)
        .with_retry_after(Duration::from_secs(7));
    assert_eq!(full.status(), Some(429));
    assert_eq!(full.retry_after(), Some(Duration::from_secs(7)));
}

#[test]
fn display_is_the_message() {
    assert_eq!(error(ErrorKind::Auth).to_string(), "upstream said no");
}

#[test]
fn is_a_std_error() {
    fn takes_error(_: &(dyn std::error::Error + Send + Sync)) {}
    takes_error(&error(ErrorKind::Timeout));
}
