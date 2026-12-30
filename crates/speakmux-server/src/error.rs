//! The error answers of the server, all in the OpenAI error shape:
//!
//! ```json
//! {"error": {"message": "...", "type": "...", "param": null, "code": "..."}}
//! ```
//!
//! Each [`Code`] has its HTTP status, its `type` and a fixed message for an
//! answer that has none of its own case in one table ([`Code::status`],
//! [`Code::kind`] and [`ApiError::of`]), and every error answer of the
//! server is an [`ApiError`] of one of them. The `message` is fixed text
//! chosen by the server for the case: it never repeats anything of the
//! request, a key, or what a provider said.

use axum::Json;
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::{ErrorKind, Refusal};

use crate::model::MODEL;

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
    /// While authentication is off, the request names a host that is not
    /// this computer, or is a browser's request from another site.
    ForbiddenHost,
    /// A page of another site tried to open a live transcription.
    ForbiddenOrigin,
    /// As many live transcriptions are open as `max_sessions` allows.
    TooManySessions,
    /// A live transcription reached one of its time limits.
    SessionExpired,
    /// The gateway key may not call a provider's own API.
    PassthroughNotAllowed,
}

/// Whether a client should repeat the request: a header the OpenAI SDKs
/// follow before their own rule for the status.
const SHOULD_RETRY: HeaderName = HeaderName::from_static("x-should-retry");

const INVALID: &str = "invalid_request_error";
const PERMISSION: &str = "permission_error";
const API: &str = "api_error";

/// One row of the table: what an answer with a code carries.
struct Row {
    status: StatusCode,
    kind: &'static str,
    name: &'static str,
    /// The fixed message of an answer that has none of its own case.
    message: &'static str,
}

/// The one table of the server: the status, the `type`, the code as
/// written and the fixed message of each code. It is a `match` with no
/// wildcard, so a code that is added has no answer until it has a row.
fn table(code: Code) -> Row {
    use StatusCode as S;
    let row = |status, kind, name, message| Row {
        status,
        kind,
        name,
        message,
    };
    match code {
        Code::InvalidApiKey => row(
            S::UNAUTHORIZED,
            "authentication_error",
            "invalid_api_key",
            "the request carries no valid gateway key",
        ),
        Code::ModelNotFound => row(
            S::NOT_FOUND,
            INVALID,
            "model_not_found",
            "`model` is neither a chain nor a `provider/model` this gateway serves for this \
             endpoint",
        ),
        Code::InvalidRequest => row(
            S::BAD_REQUEST,
            INVALID,
            "invalid_request",
            "the provider refused the request as invalid",
        ),
        Code::UnsupportedFormat => row(
            S::BAD_REQUEST,
            INVALID,
            "unsupported_format",
            "the audio format is not supported by the model",
        ),
        Code::UnsupportedLanguage => row(
            S::BAD_REQUEST,
            INVALID,
            "unsupported_language",
            "the language is not supported by the model",
        ),
        Code::UnsupportedCapability => row(
            S::BAD_REQUEST,
            INVALID,
            "unsupported_capability",
            "the model does not offer what the request asks for",
        ),
        Code::ChainKindMismatch => row(
            S::BAD_REQUEST,
            INVALID,
            "chain_kind_mismatch",
            "`model` names a chain of the other kind: speech to text for text to speech, or the \
             other way round",
        ),
        Code::InputTooLarge => row(
            S::PAYLOAD_TOO_LARGE,
            INVALID,
            "input_too_large",
            "the input is larger than the model accepts",
        ),
        Code::ProviderQuota => row(
            S::TOO_MANY_REQUESTS,
            "rate_limit_error",
            "provider_quota",
            "the provider's quota or rate limit was reached",
        ),
        Code::ProviderAuth => row(
            S::BAD_GATEWAY,
            API,
            "provider_auth",
            "the provider refused the gateway's key for it",
        ),
        Code::ProviderError => row(
            S::BAD_GATEWAY,
            API,
            "provider_error",
            "the provider failed to answer the request",
        ),
        Code::ChainExhausted => row(
            S::SERVICE_UNAVAILABLE,
            API,
            "chain_exhausted",
            "every target of the model failed or is set aside for now",
        ),
        Code::ProviderTimeout => row(
            S::GATEWAY_TIMEOUT,
            API,
            "provider_timeout",
            "no target of the model answered before the deadline",
        ),
        Code::NotFound => row(
            S::NOT_FOUND,
            INVALID,
            "not_found",
            "no endpoint of the gateway has this path",
        ),
        Code::MethodNotAllowed => row(
            S::METHOD_NOT_ALLOWED,
            INVALID,
            "method_not_allowed",
            "the endpoint of this path does not answer this method",
        ),
        Code::RequestTimeout => row(
            S::REQUEST_TIMEOUT,
            INVALID,
            "request_timeout",
            "the request body did not all arrive in time",
        ),
        Code::ForbiddenHost => row(
            S::FORBIDDEN,
            PERMISSION,
            "forbidden_host",
            "without a gateway key, the gateway answers only requests to this computer's own names",
        ),
        Code::ForbiddenOrigin => row(
            S::FORBIDDEN,
            PERMISSION,
            "forbidden_origin",
            "a page of another site may not open a live transcription",
        ),
        Code::TooManySessions => row(
            S::TOO_MANY_REQUESTS,
            "rate_limit_error",
            "too_many_sessions",
            "the gateway has as many live transcriptions open as it allows",
        ),
        Code::SessionExpired => row(
            S::REQUEST_TIMEOUT,
            INVALID,
            "session_expired",
            "the live transcription reached a time limit of the gateway",
        ),
        Code::PassthroughNotAllowed => row(
            S::FORBIDDEN,
            PERMISSION,
            "passthrough_not_allowed",
            "this gateway key may not call a provider's own API: pass-through is off for it",
        ),
    }
}

impl Code {
    /// Every code, once each.
    pub const ALL: [Self; 21] = [
        Self::InvalidApiKey,
        Self::ModelNotFound,
        Self::InvalidRequest,
        Self::UnsupportedFormat,
        Self::UnsupportedLanguage,
        Self::UnsupportedCapability,
        Self::ChainKindMismatch,
        Self::InputTooLarge,
        Self::ProviderQuota,
        Self::ProviderAuth,
        Self::ProviderError,
        Self::ChainExhausted,
        Self::ProviderTimeout,
        Self::NotFound,
        Self::MethodNotAllowed,
        Self::RequestTimeout,
        Self::ForbiddenHost,
        Self::ForbiddenOrigin,
        Self::TooManySessions,
        Self::SessionExpired,
        Self::PassthroughNotAllowed,
    ];

    /// The code as it is written in the body.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        table(self).name
    }

    /// The HTTP status of an answer with this code.
    #[must_use]
    pub fn status(self) -> StatusCode {
        table(self).status
    }

    /// The `type` field of an answer with this code.
    #[must_use]
    pub fn kind(self) -> &'static str {
        table(self).kind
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

    /// Whether an answer with this code is about what the request asks, so
    /// another request may do better.
    fn is_of_the_request(self) -> bool {
        matches!(
            self,
            Self::InvalidRequest
                | Self::UnsupportedFormat
                | Self::UnsupportedLanguage
                | Self::UnsupportedCapability
                | Self::InputTooLarge
        )
    }

    /// The code of a provider error of `kind`: the same as
    /// [`ProviderError::code`](speakmux_core::speech::ProviderError::code).
    pub(crate) fn of_kind(kind: ErrorKind) -> Self {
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

    /// The answer to a request a chain ended without one, naming no field
    /// but `model`, for a model for this computer that is not there:
    /// its code ([`Code::of_chain`]), with the reason of the gateway itself
    /// when it did not send the request for what the request asks, or for a
    /// model for this computer that is not there, and else with the code's
    /// own fixed message. A reason is fixed text ([`Refusal`]). One about the
    /// gateway's keys is for the log alone.
    #[must_use]
    pub fn of_chain(error: &ChainError) -> Self {
        let code = Code::of_chain(error);
        let refusal = match error {
            ChainError::Stopped { error, .. }
            | ChainError::Refused { error, .. }
            | ChainError::AllFailed { error, .. } => error.refusal(),
            _ => None,
        };
        match refusal {
            Some(Refusal::ModelNotHere) => {
                Self::new(code, Refusal::ModelNotHere.reason()).with_param(MODEL)
            }
            Some(refusal) if code.is_of_the_request() => Self::new(code, refusal.reason()),
            _ => Self::of(code),
        }
    }

    /// An answer with `code` and the code's own fixed message, naming no
    /// field.
    #[must_use]
    pub fn of(code: Code) -> Self {
        Self::new(code, table(code).message)
    }

    /// The code of the answer.
    #[must_use]
    pub fn code(&self) -> Code {
        self.code
    }

    /// The same answer naming `param`, the field of the request at fault.
    #[must_use]
    pub fn with_param(self, param: &'static str) -> Self {
        Self {
            param: Some(param),
            ..self
        }
    }
}

impl ApiError {
    /// The `error` object of the OpenAI shape.
    pub(crate) fn object(&self) -> Value {
        json!({
            "message": self.message,
            "type": self.code.kind(),
            "param": self.param,
            "code": self.code.as_str(),
        })
    }
}

impl IntoResponse for ApiError {
    /// The status of the code and the body in the OpenAI shape. An answer
    /// with `invalid_api_key` also carries `WWW-Authenticate: Bearer`, the
    /// scheme the server takes. One with `provider_auth` carries
    /// `x-should-retry: false`, which the OpenAI SDKs heed: they would
    /// otherwise repeat a 502, and a rejected provider key stays rejected.
    fn into_response(self) -> Response {
        let body = json!({ "error": self.object() });
        let mut response = (self.code.status(), Json(body)).into_response();
        // The usage log reads the code from here, not from the body.
        response.extensions_mut().insert(self.code);
        let extra = match self.code {
            Code::InvalidApiKey => Some((header::WWW_AUTHENTICATE, "Bearer")),
            Code::ProviderAuth => Some((SHOULD_RETRY, "false")),
            _ => None,
        };
        if let Some((name, value)) = extra {
            response
                .headers_mut()
                .insert(name, HeaderValue::from_static(value));
        }
        response
    }
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;
