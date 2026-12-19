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

/// The longest `display_name`, in characters.
pub const MAX_DISPLAY_NAME_LENGTH: usize = 60;

/// The most characters one part of a model between `/` may have for the
/// model to be repeated in a message.
const MAX_SHOWN_PART_LENGTH: usize = 64;

/// The most letters and digits a part of a model may have in a row for the
/// model to be repeated in a message. The words of real names are shorter,
/// and the random part of a key is longer.
const MAX_SHOWN_RUN_LENGTH: usize = 20;

/// How the keys of providers start, in the letter case they are written in.
/// A part of a model that starts so is taken for a key, even one whose
/// letters and digits come only in short runs:
///
/// | Start | Whose keys |
/// | --- | --- |
/// | `sk-`, `sk_` | secret keys of OpenAI and of many others |
/// | `pk-`, `pk_` | public keys, the other half of such a pair |
/// | `gsk_` | Groq |
/// | `hf_` | Hugging Face |
/// | `AIza`, `AQ.` | Google |
/// | `AKIA` | Amazon Web Services |
/// | `xai-` | xAI |
const KEY_STARTS: [&str; 10] = [
    "sk-", "sk_", "pk-", "pk_", "gsk_", "hf_", "AIza", "AQ.", "AKIA", "xai-",
];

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
/// `Systran/faster-whisper-large-v3`, `gemini-2.5-flash-preview-tts` or
/// `saarika:v2.5`.
///
/// Each of its parts between `/` must have 1 to 64 characters, each an ASCII
/// letter, a digit, `-`, `_`, `.` or `:`, with no more than 20 letters and
/// digits in a row. No part may hold a UUID, and none may start, or go on
/// after a `:`, as the keys of known providers do: with `sk-`, `sk_`, `pk-`,
/// `pk_`, `gsk_`, `hf_`, `AIza`, `AQ.`, `AKIA` or `xai-`. Anything else may
/// be a key pasted where a model belongs, so an error describes such a model
/// and does not show it. The rule for the names of providers and chains is
/// [`is_shown_name`].
///
/// This is a guess from the shape of the text, not a proof that it is no
/// key: a random key that has none of these starts and is made only of
/// short runs of letters and digits is still shown.
#[must_use]
pub fn is_shown_model(text: &str) -> bool {
    text.split('/').all(is_shown_part)
}

/// Whether `part`, the text of a model between two `/`, may be shown.
fn is_shown_part(part: &str) -> bool {
    let separator = |character: char| matches!(character, '-' | '_' | '.' | ':');
    !part.is_empty()
        && part.len() <= MAX_SHOWN_PART_LENGTH
        && part
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || separator(character))
        && part
            .split(separator)
            .all(|run| run.len() <= MAX_SHOWN_RUN_LENGTH)
        && !part.split(':').any(starts_as_a_key)
        && !holds_uuid(part)
}

/// Whether `text` starts as a known key does ([`KEY_STARTS`]).
fn starts_as_a_key(text: &str) -> bool {
    KEY_STARTS.iter().any(|start| text.starts_with(start))
}

/// Whether a UUID is anywhere in `text`: groups of 8, 4, 4, 4 and 12
/// hexadecimal digits, with `-` between them.
fn holds_uuid(text: &str) -> bool {
    let length = UUID_GROUPS.iter().sum::<usize>() + UUID_GROUPS.len() - 1;
    text.as_bytes().windows(length).any(is_uuid)
}

/// Whether `text` has the shape of a UUID.
fn is_uuid(text: &[u8]) -> bool {
    let groups = || text.split(|byte| *byte == b'-');
    groups().map(<[u8]>::len).eq(UUID_GROUPS) && groups().flatten().all(u8::is_ascii_hexdigit)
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

/// Whether `text` may be a `display_name`: 1 to [`MAX_DISPLAY_NAME_LENGTH`]
/// characters, not only whitespace, with no control character and no
/// invisible format character other than the zero-width joiner and
/// non-joiner, which Devanagari and Gujarati need to write some letters.
pub(super) fn is_display_name(text: &str) -> bool {
    let joiner = |character: char| matches!(character, '\u{200C}' | '\u{200D}');
    let hidden =
        |character: char| character.is_control() || (is_format(character) && !joiner(character));
    !text.trim().is_empty()
        && text.chars().count() <= MAX_DISPLAY_NAME_LENGTH
        && !text.chars().any(hidden)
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

/// A `display_name`, when it follows the rule of [`is_display_name`]. The
/// finding does not repeat what is written.
pub(super) fn display_name(raw: Option<&Spanned<String>>, out: &mut Findings) -> Option<String> {
    let raw = raw?;
    if is_display_name(raw.get_ref()) {
        return Some(raw.get_ref().clone());
    }
    out.push(
        raw.span().start,
        ConfigErrorKind::InvalidDisplayName,
        format!(
            "`display_name` must have 1 to {MAX_DISPLAY_NAME_LENGTH} characters, not only \
             spaces, and no control or invisible characters; what is written here is not shown"
        ),
    );
    None
}
