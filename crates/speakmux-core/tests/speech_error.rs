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

/// Every kind with no status and with the statuses on both sides of 500:
/// whether the failure is the provider's fault.
#[test]
fn every_kind_is_or_is_not_the_providers_fault() {
    // (kind, no status, 400, 499, 500, 503)
    let table = [
        (ErrorKind::Auth, [false; 5]),
        (ErrorKind::Quota, [false; 5]),
        (ErrorKind::Timeout, [true; 5]),
        (ErrorKind::Transport, [true; 5]),
        (ErrorKind::UnsupportedCapability, [false; 5]),
        (ErrorKind::UnsupportedLanguage, [false; 5]),
        (ErrorKind::UnsupportedFormat, [false; 5]),
        (ErrorKind::InputTooLarge, [false; 5]),
        (ErrorKind::InvalidRequest, [false; 5]),
        (ErrorKind::InvalidResponse, [false; 5]),
        (ErrorKind::Upstream, [true, false, false, true, true]),
    ];
    assert_eq!(table.len(), 11, "one row for every kind");
    for (kind, [bare, s400, s499, s500, s503]) in table {
        assert_eq!(error(kind).is_providers_fault(), bare, "{kind:?}");
        for (status, fault) in [(400, s400), (499, s499), (500, s500), (503, s503)] {
            assert_eq!(
                error(kind).with_status(status).is_providers_fault(),
                fault,
                "{kind:?} {status}"
            );
        }
    }
}

/// A wait the provider asked for does not change whose fault a failure is.
#[test]
fn a_retry_after_does_not_make_a_failure_the_providers_fault() {
    let wait = Duration::from_secs(7);
    assert!(
        !error(ErrorKind::Quota)
            .with_retry_after(wait)
            .is_providers_fault()
    );
    assert!(
        error(ErrorKind::Timeout)
            .with_retry_after(wait)
            .is_providers_fault()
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
