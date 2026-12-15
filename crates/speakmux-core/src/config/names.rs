//! The rules for names and models, and how a name is put into a message.

use toml::Spanned;

use super::ConfigErrorKind;
use super::error::Findings;

/// The most characters a provider name, a chain name or a provider `kind` may
/// have.
pub const MAX_NAME_LENGTH: usize = 64;

/// The most characters a name may have to be repeated in a message. A longer
/// name can still be a valid one; it is only not shown.
pub const MAX_SHOWN_NAME_LENGTH: usize = 32;

/// The most characters one part of a model between `/` may have for the
/// model to be repeated in a message.
const MAX_SHOWN_PART_LENGTH: usize = 64;

/// The most letters and digits a part of a model may have in a row for the
/// model to be repeated in a message. The words of real names are shorter,
/// and the random part of a key is longer.
const MAX_SHOWN_RUN_LENGTH: usize = 20;

/// The lengths of the groups of a UUID, which `-` separates.
const UUID_GROUPS: [usize; 5] = [8, 4, 4, 4, 12];

/// The most characters the model part of a target may have.
pub const MAX_MODEL_LENGTH: usize = 200;

/// Whether `text` is an ordinary name: 1 to [`MAX_NAME_LENGTH`] characters,
/// each a lowercase ASCII letter, a digit, `-` or `_`.
///
/// It is the rule for the name of a provider entry, the name of a chain and
/// the `kind` of a provider. Whether a name is repeated in a message is the
/// narrower rule of [`is_shown_name`].
#[must_use]
pub fn is_entry_name(text: &str) -> bool {
    let allowed = |byte: u8| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'
    };
    !text.is_empty() && text.len() <= MAX_NAME_LENGTH && text.bytes().all(allowed)
}

/// Whether `text` may be repeated in a message: an ordinary name (see
/// [`is_entry_name`]) of at most [`MAX_SHOWN_NAME_LENGTH`] characters.
///
/// Text that is not an ordinary name may be a key pasted in the wrong place,
/// and so may a long run of lowercase letters and digits, so an error
/// describes such text and does not show it.
#[must_use]
pub fn is_shown_name(text: &str) -> bool {
    is_entry_name(text) && text.len() <= MAX_SHOWN_NAME_LENGTH
}

/// Whether a model may be repeated in a message, such as
/// `Systran/faster-whisper-large-v3` or `gemini-2.5-flash-preview-tts`.
///
/// Each of its parts between `/` must have 1 to 64 characters, each an ASCII
/// letter, a digit, `-`, `_` or `.`, with no more than 20 letters and digits
/// in a row, and must not be a UUID. Anything else may be a key pasted where
/// a model belongs, so an error describes such a model and does not show
/// it. The rule for the names of providers and chains is
/// [`is_shown_name`].
#[must_use]
pub fn is_shown_model(text: &str) -> bool {
    text.split('/').all(is_shown_part)
}

/// Whether `part`, the text of a model between two `/`, may be shown.
fn is_shown_part(part: &str) -> bool {
    let separator = |character: char| matches!(character, '-' | '_' | '.');
    !part.is_empty()
        && part.len() <= MAX_SHOWN_PART_LENGTH
        && part
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || separator(character))
        && part
            .split(separator)
            .all(|run| run.len() <= MAX_SHOWN_RUN_LENGTH)
        && !is_uuid(part)
}

/// Whether `text` has the shape of a UUID: groups of 8, 4, 4, 4 and 12
/// hexadecimal digits, with `-` between them.
fn is_uuid(text: &str) -> bool {
    let is_hex = |group: &str| group.bytes().all(|byte| byte.is_ascii_hexdigit());
    text.split('-').map(str::len).eq(UUID_GROUPS) && text.split('-').all(is_hex)
}

/// Whether `text` can be the model part of a target: 1 to
/// [`MAX_MODEL_LENGTH`] characters, none of them whitespace, a control
/// character or an invisible format character (see [`is_format`]), and
/// nothing empty between two `/`, before the first or after the last.
pub(super) fn is_model(text: &str) -> bool {
    let hidden = |character: char| {
        character.is_whitespace() || character.is_control() || is_format(character)
    };
    text.chars().count() <= MAX_MODEL_LENGTH
        && !text.chars().any(hidden)
        && text.split('/').all(|part| !part.is_empty())
}

/// Whether `character` is an invisible format character: one that takes no
/// room when printed, or changes the direction of the text around it, so
/// that two models that look the same could differ, or a model could look
/// like another one.
///
/// The standard library has no test for the Unicode general category `Cf`,
/// so the ranges are written here: the soft hyphen, the Arabic and Syriac
/// marks that take no room, the Mongolian vowel separator, the zero-width
/// characters and direction marks, the direction embeddings, overrides and
/// isolates, the word joiner and the invisible operators, the deprecated
/// format characters, the byte-order mark, the interlinear annotation
/// marks, the Kaithi number signs, the Egyptian hieroglyph format controls,
/// the shorthand format controls, the musical format characters and the tag
/// characters, with which a second, unseen text can be written.
fn is_format(character: char) -> bool {
    matches!(
        character,
        '\u{00AD}'
            | '\u{0600}'..='\u{0605}'
            | '\u{061C}'
            | '\u{06DD}'
            | '\u{070F}'
            | '\u{0890}'..='\u{0891}'
            | '\u{08E2}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{110BD}'
            | '\u{110CD}'
            | '\u{13430}'..='\u{1343F}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0001}'
            | '\u{E0020}'..='\u{E007F}'
    )
}

/// `name` for a message: in backticks when it may be shown (see
/// [`is_shown_name`]), and `None` when it must not be.
pub(super) fn shown(name: &str) -> Option<String> {
    is_shown_name(name).then(|| format!("`{name}`"))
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
