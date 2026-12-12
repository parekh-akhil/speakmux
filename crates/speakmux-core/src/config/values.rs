//! Checks of single values: each returns the value when it is allowed and
//! records a finding when it is not.

use toml::Spanned;

use super::error::Findings;
use super::{ConfigErrorKind, Strategy};

/// A whole number of milliseconds, 1 or more.
pub(super) fn millis(raw: Option<&Spanned<i64>>, name: &str, out: &mut Findings) -> Option<u64> {
    let raw = raw?;
    let value = u64::try_from(*raw.get_ref())
        .ok()
        .filter(|value| *value > 0);
    if value.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::OutOfRange,
            format!("`{name}` must be a whole number of milliseconds, 1 or more"),
        );
    }
    value
}

/// A count, 1 or more.
pub(super) fn count(raw: Option<&Spanned<i64>>, name: &str, out: &mut Findings) -> Option<u32> {
    let raw = raw?;
    let value = u32::try_from(*raw.get_ref())
        .ok()
        .filter(|value| *value > 0);
    if value.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::OutOfRange,
            format!("`{name}` must be a whole number from 1 to {}", u32::MAX),
        );
    }
    value
}

/// A weight, above 0 and at most 1.
pub(super) fn weight(raw: Option<&Spanned<f64>>, name: &str, out: &mut Findings) -> Option<f64> {
    let raw = raw?;
    let value = *raw.get_ref();
    if value > 0.0 && value <= 1.0 {
        return Some(value);
    }
    out.push(
        raw.span().start,
        ConfigErrorKind::OutOfRange,
        format!("`{name}` must be above 0 and at most 1"),
    );
    None
}

/// One field of a pair in which the first must not be above the second.
pub(super) struct Bound<'a> {
    /// The field as the table wrote it, if it did.
    pub raw: Option<&'a Spanned<i64>>,
    /// The field's name.
    pub name: &'a str,
    /// The value in effect, written here or inherited.
    pub value: u64,
}

/// Records a finding when `low` is above `high`. The finding is placed on the
/// field this table wrote, `low` before `high`. When the table wrote neither,
/// both values are inherited and the table they come from reports them.
pub(super) fn ordered(low: &Bound<'_>, high: &Bound<'_>, out: &mut Findings) {
    if low.value <= high.value {
        return;
    }
    if let Some(written) = low.raw.or(high.raw) {
        out.push(
            written.span().start,
            ConfigErrorKind::ExceedsLimit,
            format!(
                "`{}` is {} and `{}` is {}; `{}` must not be above `{}`",
                low.name, low.value, high.name, high.value, low.name, high.name
            ),
        );
    }
}

/// A `strategy`; `ordered` when it is not written.
pub(super) fn strategy(raw: Option<&Spanned<String>>, out: &mut Findings) -> Strategy {
    let Some(raw) = raw else {
        return Strategy::default();
    };
    let found = Strategy::ALL
        .into_iter()
        .find(|strategy| strategy.name() == raw.get_ref());
    if found.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::UnknownStrategy,
            format!(
                "`strategy` must be one of {}",
                quoted(Strategy::ALL.map(Strategy::name))
            ),
        );
    }
    found.unwrap_or_default()
}

/// Checks the name of a provider entry or a chain. `what` is `provider` or
/// `chain`.
pub(super) fn entry_name(name: &Spanned<String>, what: &str, out: &mut Findings) {
    let allowed = |byte: u8| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'
    };
    let text = name.get_ref();
    if text.is_empty() || !text.bytes().all(allowed) {
        out.push(
            name.span().start,
            ConfigErrorKind::InvalidName,
            format!(
                "a {what} name must not be empty and may use only lowercase letters, digits, \
                 `-` and `_`"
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
