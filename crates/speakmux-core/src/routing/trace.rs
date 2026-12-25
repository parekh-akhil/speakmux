//! What a chain reports about one request: the calls it made and the
//! targets it refused, the answer and the target that gave it, or why there
//! is no answer.

use std::fmt;
use std::time::Duration;

use super::target::TargetId;
use crate::config::ChainKind;
use crate::speech::ProviderError;

/// One call to one target, or one target refused without a call because
/// the request is over one of its limits
/// ([`limits`](super::limits)).
///
/// A failed attempt keeps its error, for a log: its HTTP status
/// ([`status`](Self::status)) and its message
/// ([`provider_message`](Self::provider_message), or
/// [`refusal`](Self::refusal) when the request was not sent). `Debug` shows the status
/// and never the message, and two attempts are equal when their target,
/// outcome, latency and status are.
#[derive(Clone)]
pub struct Attempt {
    /// The target that was called or refused.
    pub target: TargetId,
    /// `Ok` when the target answered, otherwise the stable code of its error
    /// ([`ProviderError::code`]) or of the refusal.
    pub outcome: Result<(), &'static str>,
    /// How long the call took. For a call that a deadline cut, the time
    /// until it was cut; for a refusal, zero.
    pub latency: Duration,
    error: Option<ProviderError>,
}

impl Attempt {
    /// A call to `target` that answered in `latency`.
    #[must_use]
    pub fn answered(target: TargetId, latency: Duration) -> Self {
        Self {
            target,
            outcome: Ok(()),
            latency,
            error: None,
        }
    }

    /// A call to `target` that failed with `error` after `latency`, or a
    /// refusal of `target` (with a latency of zero). The outcome is the
    /// error's code.
    #[must_use]
    pub fn failed(target: TargetId, error: ProviderError, latency: Duration) -> Self {
        Self {
            target,
            outcome: Err(error.code()),
            latency,
            error: Some(error),
        }
    }

    /// The HTTP status the provider answered a failed call with, if it
    /// answered one.
    #[must_use]
    pub fn status(&self) -> Option<u16> {
        self.error.as_ref().and_then(ProviderError::status)
    }

    /// Why it failed, when it did.
    pub(super) fn error(&self) -> Option<&ProviderError> {
        self.error.as_ref()
    }

    /// Why the gateway itself did not send the request to the target: fixed
    /// text that holds nothing of a provider or of the request, for any log.
    /// `None` when it was sent.
    #[must_use]
    pub fn refusal(&self) -> Option<&'static str> {
        let refusal = self.error.as_ref().and_then(ProviderError::refusal)?;
        Some(refusal.reason())
    }

    /// The message of the error of a call that failed: the provider's own
    /// text when the provider answered with an error, the gateway's fixed
    /// text for a cut or an answer that could not be used. `None` for an
    /// answer and for a refusal, whose text is [`refusal`](Self::refusal).
    ///
    /// A provider's text may name accounts, hosts or other users: it is for
    /// a log whose operator asked for it, and for nothing else.
    #[must_use]
    pub fn provider_message(&self) -> Option<&str> {
        self.error
            .as_ref()
            .filter(|error| error.refusal().is_none())
            .map(ProviderError::message)
    }
}

impl PartialEq for Attempt {
    fn eq(&self, other: &Self) -> bool {
        self.target == other.target
            && self.outcome == other.outcome
            && self.latency == other.latency
            && self.status() == other.status()
    }
}

impl Eq for Attempt {}

impl fmt::Debug for Attempt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Attempt")
            .field("target", &self.target)
            .field("outcome", &self.outcome)
            .field("latency", &self.latency)
            .field("status", &self.status())
            .finish()
    }
}

/// The answer of a chain.
#[derive(Debug, Clone, PartialEq)]
pub struct Routed<T> {
    /// What the target answered.
    pub value: T,
    /// The target that answered.
    pub target: TargetId,
    /// Every call made and every target refused for the request, in order.
    /// The last one is the call that answered.
    pub attempts: Vec<Attempt>,
    /// How long the target that answered took: the time of its call that
    /// answered or, for text it spoke in pieces, the times of the calls
    /// that answered for its pieces, added up. A failed call and the calls
    /// of targets tried before it are not counted.
    pub latency: Duration,
}

/// Why a chain has no answer.
///
/// It prints without anything a provider said, except
/// [`Stopped`](Self::Stopped), which prints the provider's own message; an
/// adapter keeps credentials and request URLs out of that message.
/// [`Refused`](Self::Refused) prints the fixed message of the refusal. The
/// other messages name targets and stable codes and nothing else, and
/// [`AllFailed`](Self::AllFailed) has no source, so that what it holds of a
/// provider is not printed through it either. `Debug` shows each error by
/// its kind, its status and its wait, never by its message.
#[derive(Clone)]
pub enum ChainError {
    /// A target failed and the fallback rule of the chain did not allow
    /// another one to be tried.
    Stopped {
        /// The error of the last call, or the refusal of the last target.
        error: ProviderError,
        /// Every call made and every target refused, in order.
        attempts: Vec<Attempt>,
    },
    /// No call was made, and every target the request reached was refused by
    /// its limits ([`limits`](super::limits)): no retry can help, so the
    /// request ends with the refusal. When the refusals differ, `error` is
    /// the first of them.
    Refused {
        /// The first refusal, whose fixed message names the limit.
        error: ProviderError,
        /// Every target refused, in order: one attempt for each.
        attempts: Vec<Attempt>,
    },
    /// Every target that could be tried was tried and each failed or was
    /// refused, at least one call was made, and every call that failed
    /// failed with the same code, any but `invalid_request`: every target
    /// out of quota gives `provider_quota`, every key rejected
    /// `provider_auth`, and so on. The request ends with that code. A
    /// refusal is no call and does not count against the code; a call cut
    /// by a deadline counts as `provider_timeout`.
    ///
    /// Also when no call was made because the key of every target that could
    /// be sent the request is set aside as rejected: the request ends with
    /// `provider_auth`, as the one whose calls found the keys rejected did.
    AllFailed {
        /// The error of the last call that failed, whose code every failed
        /// call had; with no call, an error of kind `Auth` with fixed text.
        error: ProviderError,
        /// Every call made and every target refused, in order.
        attempts: Vec<Attempt>,
    },
    /// Every target that could be tried was tried, and each failed or was
    /// refused, with at least one call among them, and the failed calls do
    /// not share one code that may end the request (see
    /// [`AllFailed`](Self::AllFailed)).
    Exhausted {
        /// Every call made and every target refused, in order.
        attempts: Vec<Attempt>,
    },
    /// The deadline of the chain passed before a target answered.
    Deadline {
        /// Every call made and every target refused, in order.
        attempts: Vec<Attempt>,
    },
    /// The request is not of the kind the chain serves: speech to text was
    /// asked of a text-to-speech chain, or the other way round. No call was
    /// made.
    WrongKind {
        /// The kind the chain serves.
        chain: ChainKind,
        /// The kind of the request.
        asked: ChainKind,
    },
}

impl ChainError {
    /// The stable gateway error code: the provider's own code for
    /// [`Stopped`](Self::Stopped), the refusal's code for
    /// [`Refused`](Self::Refused), the code every failed call shared for
    /// [`AllFailed`](Self::AllFailed), `chain_exhausted` for
    /// [`Exhausted`](Self::Exhausted), `provider_timeout` for
    /// [`Deadline`](Self::Deadline) and `chain_kind_mismatch` for
    /// [`WrongKind`](Self::WrongKind).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Stopped { error, .. }
            | Self::Refused { error, .. }
            | Self::AllFailed { error, .. } => error.code(),
            Self::Exhausted { .. } => "chain_exhausted",
            Self::Deadline { .. } => "provider_timeout",
            Self::WrongKind { .. } => "chain_kind_mismatch",
        }
    }

    /// Every call made and every target refused for the request, in order.
    /// Empty when there was neither.
    #[must_use]
    pub fn attempts(&self) -> &[Attempt] {
        match self {
            Self::Stopped { attempts, .. }
            | Self::Refused { attempts, .. }
            | Self::AllFailed { attempts, .. }
            | Self::Exhausted { attempts }
            | Self::Deadline { attempts } => attempts,
            Self::WrongKind { .. } => &[],
        }
    }
}

impl fmt::Debug for ChainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut with_error = |name: &str, error: &ProviderError, attempts: &[Attempt]| {
            f.debug_struct(name)
                .field("error", &Unsaid(error))
                .field("attempts", &attempts)
                .finish()
        };
        match self {
            Self::Stopped { error, attempts } => with_error("Stopped", error, attempts),
            Self::Refused { error, attempts } => with_error("Refused", error, attempts),
            Self::AllFailed { error, attempts } => with_error("AllFailed", error, attempts),
            Self::Exhausted { attempts } => f
                .debug_struct("Exhausted")
                .field("attempts", attempts)
                .finish(),
            Self::Deadline { attempts } => f
                .debug_struct("Deadline")
                .field("attempts", attempts)
                .finish(),
            Self::WrongKind { chain, asked } => f
                .debug_struct("WrongKind")
                .field("chain", chain)
                .field("asked", asked)
                .finish(),
        }
    }
}

/// A provider error shown without its message.
struct Unsaid<'a>(&'a ProviderError);

impl fmt::Debug for Unsaid<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProviderError")
            .field("kind", &self.0.kind())
            .field("status", &self.0.status())
            .field("retry_after", &self.0.retry_after())
            .finish_non_exhaustive()
    }
}

impl fmt::Display for ChainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stopped { error, .. } | Self::Refused { error, .. } => write!(f, "{error}"),
            Self::AllFailed { error, attempts } if !called(attempts, error) => {
                write!(f, "no target of the chain could be called: {error}")
            }
            Self::AllFailed { error, attempts } => {
                write!(f, "every call failed with {}: ", error.code())?;
                list(attempts, f)
            }
            Self::Exhausted { attempts } if attempts.is_empty() => {
                f.write_str("no target of the chain could be tried")
            }
            Self::Exhausted { attempts } => {
                f.write_str("every target of the chain failed: ")?;
                list(attempts, f)
            }
            Self::Deadline { attempts } if attempts.is_empty() => {
                f.write_str("the deadline of the chain passed before any call was made")
            }
            Self::Deadline { attempts } => {
                f.write_str("the deadline of the chain passed: ")?;
                list(attempts, f)
            }
            Self::WrongKind { chain, asked } => {
                write!(f, "a {asked} request was sent to a {chain} chain")
            }
        }
    }
}

impl std::error::Error for ChainError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Stopped { error, .. } | Self::Refused { error, .. } => Some(error),
            Self::AllFailed { .. }
            | Self::Exhausted { .. }
            | Self::Deadline { .. }
            | Self::WrongKind { .. } => None,
        }
    }
}

/// Whether `attempts` has a failed call with the code of `error`, the error
/// of an [`AllFailed`](ChainError::AllFailed): without one no call was made,
/// and `error` holds fixed text.
fn called(attempts: &[Attempt], error: &ProviderError) -> bool {
    attempts
        .iter()
        .any(|attempt| attempt.outcome == Err(error.code()))
}

/// Writes each attempt as `<target>: <code>`, with `, ` between two. A
/// target prints as [`TargetId`] documents; the code of a call that answered
/// is `ok`.
fn list(attempts: &[Attempt], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    for (place, attempt) in attempts.iter().enumerate() {
        if place > 0 {
            f.write_str(", ")?;
        }
        write!(
            f,
            "{}: {}",
            attempt.target,
            attempt.outcome.err().unwrap_or("ok")
        )?;
    }
    Ok(())
}
