//! The fallback rule: whether a chain moves on to its next target after a
//! failed attempt, or stops and returns the error.
//!
//! Every error kind but one belongs to a [`Group`], and each group has its
//! own switch in the `[fallback]` section:
//!
//! | Error kind | Group | Switch |
//! | --- | --- | --- |
//! | `Auth` | [`Group::Auth`] | `on_auth` |
//! | `Quota` | [`Group::Quota`] | `on_quota` |
//! | `InputTooLarge` | [`Group::TooLarge`] | `on_too_large` |
//! | `UnsupportedCapability`, `UnsupportedLanguage`, `UnsupportedFormat` | [`Group::Unsupported`] | `on_unsupported` |
//! | `Timeout`, `Transport`, `InvalidResponse`, `Upstream` | [`Group::ProviderError`] | `on_provider_error` |
//! | `InvalidRequest` | none | none: the chain always stops |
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

/// The group `kind` belongs to. `None` for [`ErrorKind::InvalidRequest`],
/// which has no switch: the request itself is wrong, every provider would
/// refuse it, and the chain stops.
///
/// An [`ErrorKind::Upstream`] error is in [`Group::ProviderError`] whatever
/// its status.
#[must_use]
pub fn group(kind: ErrorKind) -> Option<Group> {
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
    /// disabled, when the switch is off, and always for
    /// [`ErrorKind::InvalidRequest`]. Only the kind of the error decides; its
    /// status and the wait the provider asked for do not.
    #[must_use]
    pub fn after(&self, error: &ProviderError) -> Outcome {
        match group(error.kind()) {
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
