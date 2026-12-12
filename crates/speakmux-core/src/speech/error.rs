use std::time::Duration;

/// Why a provider call failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The credential was rejected.
    Auth,
    /// The account is out of quota or rate limited.
    Quota,
    /// The provider did not answer in time.
    Timeout,
    /// The provider could not be reached.
    Transport,
    /// The model does not offer what the request needs.
    UnsupportedCapability,
    /// The model does not support the request's language.
    UnsupportedLanguage,
    /// The model does not accept or produce the requested audio format.
    UnsupportedFormat,
    /// The input is over the model's size or duration limit.
    InputTooLarge,
    /// The provider rejected the request as malformed.
    InvalidRequest,
    /// The provider answered with something the adapter cannot read.
    InvalidResponse,
    /// The provider answered with an error not covered above.
    Upstream,
}

/// The one error type every provider adapter returns.
#[derive(Debug, Clone, thiserror::Error)]
#[error("{message}")]
pub struct ProviderError {
    kind: ErrorKind,
    message: String,
    status: Option<u16>,
    retry_after: Option<Duration>,
}

impl ProviderError {
    /// Starts an error of `kind` with a message safe to show to an operator.
    /// The message must not contain credentials or request URLs: a URL can
    /// carry a key in its query or path.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            status: None,
            retry_after: None,
        }
    }

    /// Records the HTTP status the provider answered with.
    #[must_use]
    pub fn with_status(mut self, status: u16) -> Self {
        self.status = Some(status);
        self
    }

    /// Records how long the provider asked the caller to wait before retrying.
    #[must_use]
    pub fn with_retry_after(mut self, wait: Duration) -> Self {
        self.retry_after = Some(wait);
        self
    }

    /// Why the call failed.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The HTTP status the provider answered with, if any.
    pub fn status(&self) -> Option<u16> {
        self.status
    }

    /// How long the provider asked the caller to wait, if it said.
    pub fn retry_after(&self) -> Option<Duration> {
        self.retry_after
    }

    /// The stable gateway error code for this failure.
    pub fn code(&self) -> &'static str {
        match self.kind {
            ErrorKind::Auth => "provider_auth",
            ErrorKind::Quota => "provider_quota",
            ErrorKind::Timeout => "provider_timeout",
            ErrorKind::UnsupportedCapability => "unsupported_capability",
            ErrorKind::UnsupportedLanguage => "unsupported_language",
            ErrorKind::UnsupportedFormat => "unsupported_format",
            ErrorKind::InputTooLarge => "input_too_large",
            ErrorKind::InvalidRequest => "invalid_request",
            ErrorKind::Transport | ErrorKind::InvalidResponse | ErrorKind::Upstream => {
                "provider_error"
            }
        }
    }

    /// Whether sending the same request again may succeed. It is true for
    /// quota, timeout and transport failures and for upstream errors with a
    /// status of 500 or above, and false for everything else.
    ///
    /// This is not the rule for moving along a fallback chain. Whether a chain
    /// runs its next step is decided where chains are run: an oversized clip
    /// or a rejected key is not retryable here, yet the chain still moves on
    /// (design section 5.2).
    pub fn is_retryable(&self) -> bool {
        match self.kind {
            ErrorKind::Quota | ErrorKind::Timeout | ErrorKind::Transport => true,
            ErrorKind::Upstream => self.status.is_some_and(|status| status >= 500),
            ErrorKind::Auth
            | ErrorKind::UnsupportedCapability
            | ErrorKind::UnsupportedLanguage
            | ErrorKind::UnsupportedFormat
            | ErrorKind::InputTooLarge
            | ErrorKind::InvalidRequest
            | ErrorKind::InvalidResponse => false,
        }
    }
}
