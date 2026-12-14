//! Every error kind, for the tables of the routing tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::speech::ErrorKind;

/// The kind that follows `kind` in the declaration of `ErrorKind`; `None`
/// stands for "before the first" on the way in and "after the last" on the
/// way out. The match has no arm for "any other kind", so a kind that is
/// added does not compile here until it has a place in the row.
fn following(kind: Option<ErrorKind>) -> Option<ErrorKind> {
    match kind {
        None => Some(ErrorKind::Auth),
        Some(ErrorKind::Auth) => Some(ErrorKind::Quota),
        Some(ErrorKind::Quota) => Some(ErrorKind::Timeout),
        Some(ErrorKind::Timeout) => Some(ErrorKind::Transport),
        Some(ErrorKind::Transport) => Some(ErrorKind::UnsupportedCapability),
        Some(ErrorKind::UnsupportedCapability) => Some(ErrorKind::UnsupportedLanguage),
        Some(ErrorKind::UnsupportedLanguage) => Some(ErrorKind::UnsupportedFormat),
        Some(ErrorKind::UnsupportedFormat) => Some(ErrorKind::InputTooLarge),
        Some(ErrorKind::InputTooLarge) => Some(ErrorKind::InvalidRequest),
        Some(ErrorKind::InvalidRequest) => Some(ErrorKind::InvalidResponse),
        Some(ErrorKind::InvalidResponse) => Some(ErrorKind::Upstream),
        Some(ErrorKind::Upstream) => None,
    }
}

/// Every error kind once, in the order of the declaration. A table of a
/// test is built from this list with a match that has no arm for "any other
/// kind", so its length follows the kinds and is written nowhere.
pub fn kinds() -> Vec<ErrorKind> {
    std::iter::successors(following(None), |kind| following(Some(*kind))).collect()
}
