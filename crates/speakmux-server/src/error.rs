//! The error answers of the server, all in the OpenAI error shape:
//!
//! ```json
//! {"error": {"message": "...", "type": "...", "param": null, "code": "..."}}
//! ```
//!
//! Each [`Code`] has its HTTP status and its `type` in one table
//! ([`Code::status`] and [`Code::kind`]) and a fixed message for an answer
//! that has none of its own case ([`ApiError::of`]), and every error answer of the
//! server is an [`ApiError`] of one of them. The `message` is fixed text
//! chosen by the server for the case: it never repeats anything of the
//! request, a key, or what a provider said.

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::ErrorKind;

/// The stable code of an error answer, the `code` field of its body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    /// The request carries no gateway key, or one that is not valid.
    InvalidApiKey,
    /// The `model` names neither a chain nor a `provider/model` the gateway
    /// serves on the request's side.
    ModelNotFound,
    /// The request cannot be read, lacks a field or has a field with a
    /// value the endpoint does not take; or a provider refused it as
    /// malformed.
    InvalidRequest,
    /// The audio format is not one the gateway or the model takes.
    UnsupportedFormat,
    /// The model does not support the language of the request.
    UnsupportedLanguage,
    /// The model does not offer what the request asks for.
    UnsupportedCapability,
    /// The `model` names a chain of the other kind.
    ChainKindMismatch,
    /// The request body is larger than `max_request_bytes`, or the input is
    /// over a limit of every target that was tried.
    InputTooLarge,
    /// A provider's quota or rate limit was reached.
    ProviderQuota,
    /// A provider refused the gateway's key for it.
    ProviderAuth,
    /// A provider failed, could not be reached or gave an answer that
    /// cannot be used.
    ProviderError,
    /// Every target of the chain failed or was set aside.
    ChainExhausted,
    /// No target answered before the deadline.
    ProviderTimeout,
    /// No endpoint has the path of the request.
    NotFound,
    /// The endpoint of the path does not answer the method of the request.
    MethodNotAllowed,
    /// The request body did not all arrive in time.
    RequestTimeout,
}

const INVALID: &str = "invalid_request_error";
const API: &str = "api_error";

/// The status, the `type` and the code as written of each code: the one
/// table of the server.
fn table(code: Code) -> (StatusCode, &'static str, &'static str) {
    use StatusCode as S;
    match code {
        Code::InvalidApiKey => (S::UNAUTHORIZED, "authentication_error", "invalid_api_key"),
        Code::ModelNotFound => (S::NOT_FOUND, INVALID, "model_not_found"),
        Code::InvalidRequest => (S::BAD_REQUEST, INVALID, "invalid_request"),
        Code::UnsupportedFormat => (S::BAD_REQUEST, INVALID, "unsupported_format"),
        Code::UnsupportedLanguage => (S::BAD_REQUEST, INVALID, "unsupported_language"),
        Code::UnsupportedCapability => (S::BAD_REQUEST, INVALID, "unsupported_capability"),
        Code::ChainKindMismatch => (S::BAD_REQUEST, INVALID, "chain_kind_mismatch"),
        Code::InputTooLarge => (S::PAYLOAD_TOO_LARGE, INVALID, "input_too_large"),
        Code::ProviderQuota => (S::TOO_MANY_REQUESTS, "rate_limit_error", "provider_quota"),
        Code::ProviderAuth => (S::BAD_GATEWAY, API, "provider_auth"),
        Code::ProviderError => (S::BAD_GATEWAY, API, "provider_error"),
        Code::ChainExhausted => (S::SERVICE_UNAVAILABLE, API, "chain_exhausted"),
        Code::ProviderTimeout => (S::GATEWAY_TIMEOUT, API, "provider_timeout"),
        Code::NotFound => (S::NOT_FOUND, INVALID, "not_found"),
        Code::MethodNotAllowed => (S::METHOD_NOT_ALLOWED, INVALID, "method_not_allowed"),
        Code::RequestTimeout => (S::REQUEST_TIMEOUT, INVALID, "request_timeout"),
    }
}

/// The fixed message of each code, for an answer that has no message of
/// its own case: the answer to a request a chain did not answer.
fn message(code: Code) -> &'static str {
    match code {
        Code::InvalidApiKey => "the request carries no valid gateway key",
        Code::ModelNotFound => {
            "`model` is neither a chain nor a `provider/model` this gateway serves for this \
             endpoint"
        }
        Code::InvalidRequest => "the provider refused the request as invalid",
        Code::UnsupportedFormat => "the audio format is not supported by the model",
        Code::UnsupportedLanguage => "the language is not supported by the model",
        Code::UnsupportedCapability => "the model does not offer what the request asks for",
        Code::ChainKindMismatch => {
            "`model` names a chain of the other kind: speech to text for text to speech, or the \
             other way round"
        }
        Code::InputTooLarge => "the input is larger than the model accepts",
        Code::ProviderQuota => "the provider's quota or rate limit was reached",
        Code::ProviderAuth => "the provider refused the gateway's key for it",
        Code::ProviderError => "the provider failed to answer the request",
        Code::ChainExhausted => "every target of the model failed or is set aside for now",
        Code::ProviderTimeout => "no target of the model answered before the deadline",
        Code::NotFound => "no endpoint of the gateway has this path",
        Code::MethodNotAllowed => "the endpoint of this path does not answer this method",
        Code::RequestTimeout => "the request body did not all arrive in time",
    }
}

impl Code {
    /// The code as it is written in the body.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        table(self).2
    }

    /// The HTTP status of an answer with this code.
    #[must_use]
    pub fn status(self) -> StatusCode {
        table(self).0
    }

    /// The `type` field of an answer with this code.
    #[must_use]
    pub fn kind(self) -> &'static str {
        table(self).1
    }

    /// The code of a request a chain did not answer: the code of the
    /// provider's error or of the refusal for a request that was stopped or
    /// refused; the code every failed call shared, when the engine says they
    /// shared one ([`ChainError::AllFailed`]), such as `provider_quota` (429),
    /// `provider_auth` (502), `provider_timeout` (504) or `provider_error`
    /// (502); `chain_exhausted` for failures that differ; `provider_timeout`
    /// for the deadline; or `chain_kind_mismatch`. Which failures count as
    /// shared is the engine's rule, not the server's.
    #[must_use]
    pub fn of_chain(error: &ChainError) -> Self {
        match error {
            ChainError::Stopped { error, .. }
            | ChainError::Refused { error, .. }
            | ChainError::AllFailed { error, .. } => Self::of_kind(error.kind()),
            ChainError::Exhausted { .. } => Self::ChainExhausted,
            ChainError::Deadline { .. } => Self::ProviderTimeout,
            ChainError::WrongKind { .. } => Self::ChainKindMismatch,
        }
    }

    /// The code of a provider error of `kind`: the same as
    /// [`ProviderError::code`](speakmux_core::speech::ProviderError::code).
    fn of_kind(kind: ErrorKind) -> Self {
        match kind {
            ErrorKind::Auth => Self::ProviderAuth,
            ErrorKind::Quota => Self::ProviderQuota,
            ErrorKind::Timeout => Self::ProviderTimeout,
            ErrorKind::UnsupportedCapability => Self::UnsupportedCapability,
            ErrorKind::UnsupportedLanguage => Self::UnsupportedLanguage,
            ErrorKind::UnsupportedFormat => Self::UnsupportedFormat,
            ErrorKind::InputTooLarge => Self::InputTooLarge,
            ErrorKind::InvalidRequest => Self::InvalidRequest,
            ErrorKind::Transport | ErrorKind::InvalidResponse | ErrorKind::Upstream => {
                Self::ProviderError
            }
        }
    }
}

/// An error answer: a code, the fixed message of the case and, when one
/// field of the request is at fault, its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    code: Code,
    message: &'static str,
    param: Option<&'static str>,
}

impl ApiError {
    /// An answer with `code` and the fixed `message` of the case, naming no
    /// field.
    #[must_use]
    pub fn new(code: Code, message: &'static str) -> Self {
        Self {
            code,
            message,
            param: None,
        }
    }

    /// An answer with `code` and the code's own fixed message, naming no
    /// field: the answer to a request a chain did not answer.
    #[must_use]
    pub fn of(code: Code) -> Self {
        Self::new(code, message(code))
    }

    /// The same answer naming `param`, the field of the request at fault.
    #[must_use]
    pub fn with_param(self, param: &'static str) -> Self {
        Self {
            param: Some(param),
            ..self
        }
    }

    /// The code of the answer.
    #[must_use]
    pub fn code(&self) -> Code {
        self.code
    }
}

impl IntoResponse for ApiError {
    /// The status of the code and the body in the OpenAI shape. An answer
    /// with `invalid_api_key` also carries `WWW-Authenticate: Bearer`, the
    /// scheme the server takes.
    fn into_response(self) -> Response {
        let body = json!({
            "error": {
                "message": self.message,
                "type": self.code.kind(),
                "param": self.param,
                "code": self.code.as_str(),
            }
        });
        let mut response = (self.code.status(), Json(body)).into_response();
        if self.code == Code::InvalidApiKey {
            response
                .headers_mut()
                .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
        response
    }
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;
