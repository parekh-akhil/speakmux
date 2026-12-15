//! The table of error codes: each code's status, `type` and name, and the
//! code of each way a chain can end without an answer.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::config::ChainKind;
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::{ErrorKind, ProviderError};

use super::*;

#[test]
fn every_code_has_its_status_and_type() {
    let invalid = "invalid_request_error";
    let expected = [
        (
            Code::InvalidApiKey,
            401,
            "authentication_error",
            "invalid_api_key",
        ),
        (Code::ModelNotFound, 404, invalid, "model_not_found"),
        (Code::InvalidRequest, 400, invalid, "invalid_request"),
        (Code::UnsupportedFormat, 400, invalid, "unsupported_format"),
        (
            Code::UnsupportedLanguage,
            400,
            invalid,
            "unsupported_language",
        ),
        (
            Code::UnsupportedCapability,
            400,
            invalid,
            "unsupported_capability",
        ),
        (Code::ChainKindMismatch, 400, invalid, "chain_kind_mismatch"),
        (Code::InputTooLarge, 413, invalid, "input_too_large"),
        (
            Code::ProviderQuota,
            429,
            "rate_limit_error",
            "provider_quota",
        ),
        (Code::ProviderAuth, 502, "api_error", "provider_auth"),
        (Code::ProviderError, 502, "api_error", "provider_error"),
        (Code::ChainExhausted, 503, "api_error", "chain_exhausted"),
        (Code::ProviderTimeout, 504, "api_error", "provider_timeout"),
        (Code::NotFound, 404, invalid, "not_found"),
        (Code::MethodNotAllowed, 405, invalid, "method_not_allowed"),
        (Code::RequestTimeout, 408, invalid, "request_timeout"),
    ];
    for (code, status, kind, name) in expected {
        assert_eq!(code.status().as_u16(), status, "{code:?}");
        assert_eq!(code.kind(), kind, "{code:?}");
        assert_eq!(code.as_str(), name, "{code:?}");
        assert!(!ApiError::of(code).message.is_empty(), "{code:?}");
    }
}

/// A request stopped or refused gets the code of its error, the same as
/// the engine's own code for it; the other ends have codes of their own.
#[test]
fn a_chain_error_gets_the_code_the_engine_gives_it() {
    let kinds = [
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
    for kind in kinds {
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
    for ended in others {
        assert_eq!(Code::of_chain(&ended).as_str(), ended.code());
    }
}
