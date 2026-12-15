//! The error answers of the server, all in the OpenAI error shape:
//!
//! ```json
//! {"error": {"message": "...", "type": "...", "param": null, "code": "..."}}
//! ```
//!
//! Each [`Code`] has its HTTP status and its `type` in one table
//! ([`Code::status`] and [`Code::kind`]), and every error answer of the
//! server is an [`ApiError`] of one of them. The `message` is fixed text
//! chosen by the server for the case: it never repeats anything of the
//! request, a key, or what a provider said.

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;

/// The stable code of an error answer, the `code` field of its body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    /// The request carries no gateway key, or one that is not valid.
    InvalidApiKey,
    /// The request body is larger than `max_request_bytes`.
    InputTooLarge,
    /// No endpoint has the path of the request.
    NotFound,
    /// The endpoint of the path does not answer the method of the request.
    MethodNotAllowed,
}

impl Code {
    /// The code as it is written in the body.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidApiKey => "invalid_api_key",
            Self::InputTooLarge => "input_too_large",
            Self::NotFound => "not_found",
            Self::MethodNotAllowed => "method_not_allowed",
        }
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
}

/// The status and `type` of each code: the one table of the server.
fn table(code: Code) -> (StatusCode, &'static str) {
    match code {
        Code::InvalidApiKey => (StatusCode::UNAUTHORIZED, "authentication_error"),
        Code::InputTooLarge => (StatusCode::PAYLOAD_TOO_LARGE, "invalid_request_error"),
        Code::NotFound => (StatusCode::NOT_FOUND, "invalid_request_error"),
        Code::MethodNotAllowed => (StatusCode::METHOD_NOT_ALLOWED, "invalid_request_error"),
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
    /// An answer with `code` and the fixed `message`, naming no field.
    #[must_use]
    pub fn new(code: Code, message: &'static str) -> Self {
        Self {
            code,
            message,
            param: None,
        }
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
mod tests {
    use super::*;

    #[test]
    fn every_code_has_its_status_and_type() {
        let expected = [
            (
                Code::InvalidApiKey,
                401,
                "authentication_error",
                "invalid_api_key",
            ),
            (
                Code::InputTooLarge,
                413,
                "invalid_request_error",
                "input_too_large",
            ),
            (Code::NotFound, 404, "invalid_request_error", "not_found"),
            (
                Code::MethodNotAllowed,
                405,
                "invalid_request_error",
                "method_not_allowed",
            ),
        ];
        for (code, status, kind, name) in expected {
            assert_eq!(code.status().as_u16(), status, "{code:?}");
            assert_eq!(code.kind(), kind, "{code:?}");
            assert_eq!(code.as_str(), name, "{code:?}");
        }
    }
}
