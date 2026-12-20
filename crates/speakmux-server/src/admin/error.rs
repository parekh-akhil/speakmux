//! The error answers of the admin API: the OpenAI error shape, as the public
//! API answers, with codes of their own.

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;

/// What went wrong with a request to the admin API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminError {
    /// The request needs a signed-in admin and has no running session.
    NotSignedIn,
    /// The password is not the admin password.
    WrongPassword,
    /// The setup code is wrong, used or past its hour.
    SetupCodeInvalid,
    /// The admin password is set already, so setup is over.
    AlreadySetUp,
    /// No admin password is set yet: setup comes first.
    NotSetUp,
    /// A request that changes something lacks `X-Speakmux-Request: 1`, or
    /// does not come from the gateway's own page.
    ForbiddenOrigin,
    /// The request comes from another computer and `allow_remote` is off.
    NotLocal,
    /// Too many failed tries; the next is taken after `retry_after` seconds.
    TooManyTries {
        /// The seconds to wait.
        retry_after: u64,
    },
    /// The new password breaks a rule; the message says which.
    WeakPassword(&'static str),
    /// The body cannot be read as the endpoint expects.
    InvalidRequest,
    /// A value of the query is not one the endpoint takes; the field names
    /// which.
    InvalidQuery(&'static str),
    /// No endpoint of the admin API has this path.
    NotFound,
    /// The usage log keeps no request with this number: it never existed,
    /// or it was removed as old.
    NoSuchRequest,
    /// The store failed.
    Store,
}

impl AdminError {
    /// The status, the `type`, the code and the message of the answer.
    fn parts(&self) -> (StatusCode, &'static str, &'static str, &'static str) {
        use StatusCode as S;
        const AUTH: &str = "authentication_error";
        const PERMISSION: &str = "permission_error";
        const INVALID: &str = "invalid_request_error";
        match self {
            Self::NotSignedIn => (
                S::UNAUTHORIZED,
                AUTH,
                "not_signed_in",
                "sign in to the web page first",
            ),
            Self::WrongPassword => (
                S::UNAUTHORIZED,
                AUTH,
                "wrong_password",
                "the password is not the admin password",
            ),
            Self::SetupCodeInvalid => (
                S::FORBIDDEN,
                PERMISSION,
                "setup_code_invalid",
                "the setup link is wrong, used or older than an hour; restart `speakmux serve` \
                 for a new one",
            ),
            Self::AlreadySetUp => (
                S::CONFLICT,
                INVALID,
                "already_set_up",
                "the admin password is set already; sign in instead",
            ),
            Self::NotSetUp => (
                S::CONFLICT,
                INVALID,
                "not_set_up",
                "no admin password is set yet; open the setup link that `speakmux serve` printed",
            ),
            Self::ForbiddenOrigin => (
                S::FORBIDDEN,
                PERMISSION,
                "forbidden_origin",
                "a change must come from the gateway's own web page",
            ),
            Self::NotLocal => (
                S::FORBIDDEN,
                PERMISSION,
                "admin_not_local",
                "the admin API answers only this computer; `allow_remote` in `[admin]` opens it \
                 to others",
            ),
            Self::TooManyTries { .. } => (
                S::TOO_MANY_REQUESTS,
                "rate_limit_error",
                "too_many_tries",
                "too many failed tries; wait before the next one",
            ),
            Self::WeakPassword(message) => (S::BAD_REQUEST, INVALID, "weak_password", message),
            Self::InvalidRequest => (
                S::BAD_REQUEST,
                INVALID,
                "invalid_request",
                "the request body is not what this endpoint takes",
            ),
            Self::InvalidQuery(_) => (
                S::BAD_REQUEST,
                INVALID,
                "invalid_request",
                "a value of the query is not one this endpoint takes",
            ),
            Self::NotFound => (
                S::NOT_FOUND,
                INVALID,
                "not_found",
                "no endpoint of the admin API has this path",
            ),
            Self::NoSuchRequest => (
                S::NOT_FOUND,
                INVALID,
                "not_found",
                "the usage log keeps no request with this number",
            ),
            Self::Store => (
                S::INTERNAL_SERVER_ERROR,
                "api_error",
                "store_error",
                "the gateway could not read or write its store; its log says why",
            ),
        }
    }

    /// The code of the answer, as its body writes it.
    #[must_use]
    pub fn code(&self) -> &'static str {
        self.parts().2
    }
}

impl IntoResponse for AdminError {
    fn into_response(self) -> Response {
        let (status, kind, code, message) = self.parts();
        let param = match self {
            Self::WeakPassword(_) | Self::WrongPassword => Some("password"),
            Self::SetupCodeInvalid => Some("code"),
            Self::InvalidQuery(param) => Some(param),
            _ => None,
        };
        let body = json!({
            "error": { "message": message, "type": kind, "param": param, "code": code }
        });
        let mut response = (status, Json(body)).into_response();
        if let Self::TooManyTries { retry_after } = self
            && let Ok(value) = HeaderValue::from_str(&retry_after.to_string())
        {
            response.headers_mut().insert(header::RETRY_AFTER, value);
        }
        response
    }
}
