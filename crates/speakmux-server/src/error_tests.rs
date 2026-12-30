//! The table of error codes: each code's status, `type` and name, and the
//! code of each way a chain can end without an answer.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::config::ChainKind;
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::{ErrorKind, ProviderError};

use super::*;

/// The place of `code` in [`Code::ALL`]. The match has no wildcard, so a
/// code that is added does not compile until it is listed here, and the
/// test below then fails until it is in `ALL` too.
fn place(code: Code) -> usize {
    match code {
        Code::InvalidApiKey => 0,
        Code::ModelNotFound => 1,
        Code::InvalidRequest => 2,
        Code::UnsupportedFormat => 3,
        Code::UnsupportedLanguage => 4,
        Code::UnsupportedCapability => 5,
        Code::ChainKindMismatch => 6,
        Code::InputTooLarge => 7,
        Code::ProviderQuota => 8,
        Code::ProviderAuth => 9,
        Code::ProviderError => 10,
        Code::ChainExhausted => 11,
        Code::ProviderTimeout => 12,
        Code::NotFound => 13,
        Code::MethodNotAllowed => 14,
        Code::RequestTimeout => 15,
        Code::ForbiddenHost => 16,
        Code::ForbiddenOrigin => 17,
        Code::TooManySessions => 18,
        Code::SessionExpired => 19,
        Code::PassthroughNotAllowed => 20,
    }
}

#[test]
fn every_code_is_in_the_table_once() {
    assert_eq!(Code::ALL.len(), 21);
    for (at, code) in Code::ALL.iter().enumerate() {
        assert_eq!(place(*code), at, "{code:?}");
    }
}

#[test]
fn every_code_has_its_status_type_and_a_fixed_message() {
    let invalid = "invalid_request_error";
    let expected = [
        (401, "authentication_error", "invalid_api_key"),
        (404, invalid, "model_not_found"),
        (400, invalid, "invalid_request"),
        (400, invalid, "unsupported_format"),
        (400, invalid, "unsupported_language"),
        (400, invalid, "unsupported_capability"),
        (400, invalid, "chain_kind_mismatch"),
        (413, invalid, "input_too_large"),
        (429, "rate_limit_error", "provider_quota"),
        (502, "api_error", "provider_auth"),
        (502, "api_error", "provider_error"),
        (503, "api_error", "chain_exhausted"),
        (504, "api_error", "provider_timeout"),
        (404, invalid, "not_found"),
        (405, invalid, "method_not_allowed"),
        (408, invalid, "request_timeout"),
        (403, "permission_error", "forbidden_host"),
        (403, "permission_error", "forbidden_origin"),
        (429, "rate_limit_error", "too_many_sessions"),
        (408, invalid, "session_expired"),
        (403, "permission_error", "passthrough_not_allowed"),
    ];
    let mut names = std::collections::BTreeSet::new();
    for code in Code::ALL {
        let (status, kind, name) = expected[place(code)];
        assert_eq!(code.status().as_u16(), status, "{code:?}");
        assert_eq!(code.kind(), kind, "{code:?}");
        assert_eq!(code.as_str(), name, "{code:?}");
        assert!(names.insert(name), "{name} twice");
        let message = ApiError::of(code).message;
        assert!(!message.is_empty(), "{code:?}");
        assert!(
            !message.contains(['{', '}', '%', '\n']),
            "{code:?}: {message}"
        );
        assert!(message.is_ascii(), "{code:?}: {message}");
    }
}

/// Every kind of provider error reaches a code of the table, the same as
/// the error's own code.
#[test]
fn every_error_kind_reaches_its_code_in_the_table() {
    // The match has no wildcard: a kind that is added must be listed.
    let listed = |kind: ErrorKind| match kind {
        ErrorKind::Auth
        | ErrorKind::Quota
        | ErrorKind::Timeout
        | ErrorKind::Transport
        | ErrorKind::UnsupportedCapability
        | ErrorKind::UnsupportedLanguage
        | ErrorKind::UnsupportedFormat
        | ErrorKind::InputTooLarge
        | ErrorKind::InvalidRequest
        | ErrorKind::InvalidResponse
        | ErrorKind::Upstream => kind,
    };
    for kind in KINDS {
        let error = ProviderError::new(listed(kind), "zq-provider-text");
        let code = Code::of_kind(kind);
        assert!(Code::ALL.contains(&code));
        assert_eq!(code.as_str(), error.code(), "{kind:?}");
    }
}

const KINDS: [ErrorKind; 11] = [
    ErrorKind::Auth,
    ErrorKind::Quota,
    ErrorKind::Timeout,
    ErrorKind::Transport,
    ErrorKind::UnsupportedCapability,
    ErrorKind::UnsupportedLanguage,
    ErrorKind::UnsupportedFormat,
    ErrorKind::InputTooLarge,
    ErrorKind::InvalidRequest,
    ErrorKind::InvalidResponse,
    ErrorKind::Upstream,
];

/// A request stopped or refused gets the code of its error, the same as
/// the engine's own code for it; the other ends have codes of their own.
#[test]
fn a_chain_error_gets_the_code_the_engine_gives_it() {
    let mut seen = std::collections::BTreeSet::new();
    for kind in KINDS {
        let error = ProviderError::new(kind, "zq-provider-text");
        for ended in [
            ChainError::Stopped {
                error: error.clone(),
                attempts: Vec::new(),
            },
            ChainError::Refused {
                error: error.clone(),
                attempts: Vec::new(),
            },
            ChainError::AllFailed {
                error: error.clone(),
                attempts: Vec::new(),
            },
        ] {
            assert_eq!(Code::of_chain(&ended).as_str(), ended.code(), "{kind:?}");
            seen.insert(end(&ended));
        }
    }
    let others = [
        ChainError::Exhausted {
            attempts: Vec::new(),
        },
        ChainError::Deadline {
            attempts: Vec::new(),
        },
        ChainError::WrongKind {
            chain: ChainKind::Tts,
            asked: ChainKind::Stt,
        },
    ];
    for ended in &others {
        assert_eq!(Code::of_chain(ended).as_str(), ended.code());
        seen.insert(end(ended));
    }
    assert_eq!(seen.len(), 6, "every way a chain ends: {seen:?}");
}

/// The gateway's own reason not to send a request reaches the client when it
/// is about the request. One about the gateway's keys does not, and neither
/// does what a provider said.
#[test]
fn a_reason_about_the_request_is_the_message() {
    const REASON: &str = "zq-this target returns text only";
    let answer = |error: ProviderError| {
        ApiError::of_chain(&ChainError::Refused {
            error,
            attempts: Vec::new(),
        })
    };
    let ours = |kind| answer(ProviderError::refused(kind, Refusal::Other(REASON))).message;
    let of_the_request = [
        ErrorKind::UnsupportedCapability,
        ErrorKind::UnsupportedLanguage,
        ErrorKind::UnsupportedFormat,
        ErrorKind::InputTooLarge,
        ErrorKind::InvalidRequest,
    ];
    for kind in KINDS {
        let fixed = ApiError::of(Code::of_kind(kind)).message;
        let expected = if of_the_request.contains(&kind) {
            REASON
        } else {
            fixed
        };
        assert_eq!(ours(kind), expected, "{kind:?}");
        let theirs = answer(ProviderError::new(kind, "zq-provider-text"));
        assert_eq!(theirs.message, fixed, "{kind:?}");
    }
    let missing = ProviderError::refused(ErrorKind::Upstream, Refusal::ModelNotHere);
    let missing = answer(missing);
    assert_eq!(missing.message, Refusal::ModelNotHere.reason());
    assert_eq!(missing.param, Some("model"));
}

/// The name of the way `ended` ended. The match has no wildcard, so a way
/// that is added must be listed, and the test above then checks it.
fn end(ended: &ChainError) -> &'static str {
    match ended {
        ChainError::Stopped { .. } => "stopped",
        ChainError::Refused { .. } => "refused",
        ChainError::AllFailed { .. } => "all failed",
        ChainError::Exhausted { .. } => "exhausted",
        ChainError::Deadline { .. } => "deadline",
        ChainError::WrongKind { .. } => "wrong kind",
    }
}

#[test]
fn only_provider_auth_says_not_to_retry() {
    for code in Code::ALL {
        let response = ApiError::of(code).into_response();
        let said = response.headers().get("x-should-retry");
        let expected = (code == Code::ProviderAuth).then_some("false");
        assert_eq!(
            said.map(|value| value.to_str().unwrap()),
            expected,
            "{code:?}"
        );
    }
}
