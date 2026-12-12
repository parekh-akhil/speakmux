//! The fallback rule: whether a chain moves on to its next target after a
//! failed attempt, or stops and returns the error.
//!
//! Every error but an invalid request belongs to a [`Group`], and each
//! group has its own switch in the `[fallback]` section:
//!
//! | Error kind | Group | Switch |
//! | --- | --- | --- |
//! | `Auth` | [`Group::Auth`] | `on_auth` |
//! | `Quota` | [`Group::Quota`] | `on_quota` |
//! | `InputTooLarge` | [`Group::TooLarge`] | `on_too_large` |
//! | `UnsupportedCapability`, `UnsupportedLanguage`, `UnsupportedFormat` | [`Group::Unsupported`] | `on_unsupported` |
//! | `InvalidRequest` with status 404 | [`Group::Unsupported`] | `on_unsupported` |
//! | `Timeout`, `Transport`, `InvalidResponse`, `Upstream` | [`Group::ProviderError`] | `on_provider_error` |
//! | `InvalidRequest` with any other status or with none | none | none: the chain always stops |
//!
//! An invalid request stops the chain because the request itself is wrong
//! and every provider would refuse it. That does not hold for a status of
//! 404. Each target is sent its own model, so a 404 says that this target
//! does not know the model or the path: a model that was retired or
//! mistyped, or a base URL with the wrong path. Another target may well
//! answer, so the chain treats it as something this target lacks.
//!
//! The rule decides and nothing more. It keeps nothing between calls.

use crate::config::FallbackConfig;
use crate::speech::{ErrorKind, ProviderError};

/// What a chain does after a failed attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome {
    /// Try the next target of the step, and after the last one the next
    /// step.
    MoveOn,
    /// Return the error to the caller. No other target is tried.
    Stop,
}

/// A group of error kinds that one switch of `[fallback]` turns on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    /// The provider rejected the credential.
    Auth,
    /// The account is out of quota or rate limited.
    Quota,
    /// The provider found the input too large.
    TooLarge,
    /// The provider lacks the capability, the language or the format.
    Unsupported,
    /// The provider itself failed: a timeout, a transport error, an error
    /// status or an answer that could not be read.
    ProviderError,
}

impl Group {
    /// The name of the group's switch in the `[fallback]` section.
    #[must_use]
    pub fn field(self) -> &'static str {
        match self {
            Self::Auth => "on_auth",
            Self::Quota => "on_quota",
            Self::TooLarge => "on_too_large",
            Self::Unsupported => "on_unsupported",
            Self::ProviderError => "on_provider_error",
        }
    }
}

/// The status of an answer that says the provider does not know what was
/// asked for: the model, or the path of the request.
const NOT_FOUND: u16 = 404;

/// The group an error of `kind` with `status` belongs to.
///
/// `None` for an [`ErrorKind::InvalidRequest`], which has no switch: the
/// request itself is wrong, every provider would refuse it, and the chain
/// stops. The one exception is an invalid request with status 404, which is
/// in [`Group::Unsupported`]: this target does not know the model or the
/// path, and another may.
///
/// The status places no other kind. An [`ErrorKind::Upstream`] error is in
/// [`Group::ProviderError`] whatever its status.
#[must_use]
pub fn group(kind: ErrorKind, status: Option<u16>) -> Option<Group> {
    // No arm for "any other kind": a kind that is added does not compile
    // until it is placed here.
    match kind {
        ErrorKind::Auth => Some(Group::Auth),
        ErrorKind::Quota => Some(Group::Quota),
        ErrorKind::InputTooLarge => Some(Group::TooLarge),
        ErrorKind::UnsupportedCapability
        | ErrorKind::UnsupportedLanguage
        | ErrorKind::UnsupportedFormat => Some(Group::Unsupported),
        ErrorKind::Timeout
        | ErrorKind::Transport
        | ErrorKind::InvalidResponse
        | ErrorKind::Upstream => Some(Group::ProviderError),
        ErrorKind::InvalidRequest if status == Some(NOT_FOUND) => Some(Group::Unsupported),
        ErrorKind::InvalidRequest => None,
    }
}

/// The fallback rule of one chain, built from its `[fallback]` section.
///
/// It copies the switches, so it does not borrow the configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FallbackRule {
    enabled: bool,
    on_auth: bool,
    on_quota: bool,
    on_too_large: bool,
    on_unsupported: bool,
    on_provider_error: bool,
}

impl FallbackRule {
    /// The rule that `config` describes.
    #[must_use]
    pub fn new(config: &FallbackConfig) -> Self {
        Self {
            enabled: config.enabled,
            on_auth: config.on_auth,
            on_quota: config.on_quota,
            on_too_large: config.on_too_large,
            on_unsupported: config.on_unsupported,
            on_provider_error: config.on_provider_error,
        }
    }

    /// What the chain does after an attempt failed with `error`.
    ///
    /// [`Outcome::MoveOn`] when the rule is enabled and the switch of the
    /// error's [`group`] is on. [`Outcome::Stop`] otherwise: when the rule is
    /// disabled, when the switch is off, and for an
    /// [`ErrorKind::InvalidRequest`] with any status but 404. The kind of
    /// the error decides, and for an invalid request its status; the wait
    /// the provider asked for does not.
    #[must_use]
    pub fn after(&self, error: &ProviderError) -> Outcome {
        match group(error.kind(), error.status()) {
            Some(group) if self.enabled && self.is_on(group) => Outcome::MoveOn,
            Some(_) | None => Outcome::Stop,
        }
    }

    /// Whether the switch of `group` is on.
    fn is_on(&self, group: Group) -> bool {
        match group {
            Group::Auth => self.on_auth,
            Group::Quota => self.on_quota,
            Group::TooLarge => self.on_too_large,
            Group::Unsupported => self.on_unsupported,
            Group::ProviderError => self.on_provider_error,
        }
    }
}
