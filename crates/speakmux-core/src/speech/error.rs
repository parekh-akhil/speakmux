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

/// Why the gateway itself did not send a request to a target. It is fixed
/// text: nothing of it comes from a provider or from the request, so a log
/// may always hold it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The target lists its voices, and the voice of the request is not
    /// among them.
    UnknownVoice,
    /// The target is a model for this computer that was not downloaded yet, or
    /// whose files are damaged.
    ModelNotHere,
    /// Any other reason, in words.
    Other(&'static str),
}

impl Refusal {
    /// The reason in words.
    #[must_use]
    pub fn reason(self) -> &'static str {
        match self {
            Self::UnknownVoice => "the voice is not one this target offers",
            Self::ModelNotHere => {
                "the model is not on this computer; `speakmux model get` downloads it"
            }
            Self::Other(reason) => reason,
        }
    }
}

/// The one error type every provider adapter returns.
#[derive(Debug, Clone, thiserror::Error)]
#[error("{message}")]
pub struct ProviderError {
    kind: ErrorKind,
    message: String,
    status: Option<u16>,
    retry_after: Option<Duration>,
    refusal: Option<Refusal>,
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
            refusal: None,
        }
    }

    /// An error of `kind` for a request the gateway itself did not send,
    /// with the reason as its message. Use [`new`](Self::new) for an error
    /// that came of a call: its text may be the provider's.
    pub fn refused(kind: ErrorKind, refusal: Refusal) -> Self {
        Self {
            refusal: Some(refusal),
            ..Self::new(kind, refusal.reason())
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

    /// The message: the provider's own text for an error the provider
    /// answered with, which an adapter has kept free of credentials and
    /// request URLs but which may still name accounts or hosts; fixed text
    /// otherwise. It is what `Display` prints.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Why the gateway did not send the request, when it did not
    /// ([`refused`](Self::refused)). `None` for an error that came of a
    /// call.
    pub fn refusal(&self) -> Option<Refusal> {
        self.refusal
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

    /// Whether the failure shows the provider itself to be slow, unreachable
    /// or broken. It is true for a timeout, for a transport failure, and for
    /// an upstream error with a status of 500 or above or with no status at
    /// all; and false for everything else, which is about the request, the
    /// key or the account and says nothing of how well the provider works.
    ///
    /// | Kind | The provider's fault |
    /// | --- | --- |
    /// | `Timeout`, `Transport` | yes, whatever the status |
    /// | `Upstream` | yes with a status of 500 or above or with none; no below 500 |
    /// | `Auth`, `Quota`, `InputTooLarge`, `InvalidRequest`, `InvalidResponse`, the three `Unsupported` kinds | no, whatever the status |
    ///
    /// A [`refusal`](Self::refusal) is never the provider's fault, whatever the
    /// kind: nothing was asked of it.
    ///
    /// This is the one place that says so. Routing counts such failures in a
    /// row to set a target aside, and counts each as a slow call when it
    /// orders targets by latency. It differs from
    /// [`is_retryable`](Self::is_retryable) in two rows: a quota error may be
    /// worth sending again and is not the provider's fault, and an upstream
    /// error without a status is the provider's fault and is not sent again.
    pub fn is_providers_fault(&self) -> bool {
        if self.refusal.is_some() {
            return false;
        }
        // No arm for "any other kind": a kind that is added does not compile
        // until it is placed here.
        match self.kind {
            ErrorKind::Timeout | ErrorKind::Transport => true,
            ErrorKind::Upstream => self.status.is_none_or(|status| status >= 500),
            ErrorKind::Auth
            | ErrorKind::Quota
            | ErrorKind::UnsupportedCapability
            | ErrorKind::UnsupportedLanguage
            | ErrorKind::UnsupportedFormat
            | ErrorKind::InputTooLarge
            | ErrorKind::InvalidRequest
            | ErrorKind::InvalidResponse => false,
        }
    }
}
