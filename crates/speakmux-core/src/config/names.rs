//! The rules for names and models, and how a name is put into a message.

use toml::Spanned;

use super::ConfigErrorKind;
use super::error::Findings;

/// The most characters a provider name, a chain name or a provider `kind` may
/// have.
pub const MAX_NAME_LENGTH: usize = 64;

/// The most characters the model part of a target may have.
pub const MAX_MODEL_LENGTH: usize = 200;

/// Whether `text` is an ordinary name: 1 to [`MAX_NAME_LENGTH`] characters,
/// each a lowercase ASCII letter, a digit, `-` or `_`.
///
/// It is the rule for the name of a provider entry, the name of a chain and
/// the `kind` of a provider. It is also the rule for repeating a name in a
/// message: text that is not an ordinary name may be a key pasted in the
/// wrong place, so an error describes it and does not show it.
#[must_use]
pub fn is_entry_name(text: &str) -> bool {
    let allowed = |byte: u8| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'
    };
    !text.is_empty() && text.len() <= MAX_NAME_LENGTH && text.bytes().all(allowed)
}

/// Whether `text` can be the model part of a target: 1 to
/// [`MAX_MODEL_LENGTH`] characters, none of them whitespace or a control
/// character, and nothing empty between two `/`, before the first or after
/// the last.
pub(super) fn is_model(text: &str) -> bool {
    text.chars().count() <= MAX_MODEL_LENGTH
        && !text
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
        && text.split('/').all(|part| !part.is_empty())
}

/// `name` for a message: in backticks when it is an ordinary name, and
/// `None` when it must not be shown.
pub(super) fn shown(name: &str) -> Option<String> {
    is_entry_name(name).then(|| format!("`{name}`"))
}

/// Checks a name written at `name`'s place. `what` says what it names, for
/// example `a provider name`. The finding does not repeat the name.
pub(super) fn entry_name(name: &Spanned<String>, what: &str, out: &mut Findings) {
    if !is_entry_name(name.get_ref()) {
        out.push(
            name.span().start,
            ConfigErrorKind::InvalidName,
            format!(
                "{what} must have 1 to {MAX_NAME_LENGTH} characters and may use only lowercase \
                 letters, digits, `-` and `_`"
            ),
        );
    }
}

/// Names for a message: `` `a`, `b`, `c` ``.
pub(super) fn quoted<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    names
        .into_iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ")
}
