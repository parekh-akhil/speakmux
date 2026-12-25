//! Checks of single values: each returns the value when it is allowed and
//! records a finding when it is not.

use toml::Spanned;

use super::error::Findings;
pub(super) use super::names::quoted;
use super::raw::Whole;
use super::{ConfigErrorKind, Strategy};

/// The largest value of a field that holds milliseconds: 24 hours.
pub const MAX_MILLIS: u64 = 86_400_000;

/// The largest value of `max_attempts`, `failure_threshold` and
/// `explore_one_in`. The first two start at 1 and `explore_one_in` at
/// [`MIN_EXPLORE_ONE_IN`].
pub const MAX_COUNT: u32 = 1_000;

/// The smallest value of `explore_one_in`. With 1 every request would put a
/// target other than the fastest first, and the fastest would never be
/// tried first.
pub const MIN_EXPLORE_ONE_IN: u32 = 2;

/// The largest value of a field in seconds: 24 hours.
const MAX_SECONDS: u32 = 86_400;

/// The largest value of `max_connections`.
pub const MAX_CONNECTIONS: u32 = 65_535;

/// The smallest value of `max_request_bytes`: 1 KiB.
pub const MIN_REQUEST_BYTES: u64 = 1024;

/// The largest value of `max_request_bytes`: 1 GiB.
pub const MAX_REQUEST_BYTES: u64 = 1024 * 1024 * 1024;

/// A whole number of bytes, from [`MIN_REQUEST_BYTES`] to
/// [`MAX_REQUEST_BYTES`].
pub(super) fn request_bytes(
    raw: Option<&Spanned<Whole>>,
    name: &str,
    out: &mut Findings,
) -> Option<u64> {
    let raw = raw?;
    let value = raw
        .get_ref()
        .0
        .and_then(|value| u64::try_from(value).ok())
        .filter(|value| (MIN_REQUEST_BYTES..=MAX_REQUEST_BYTES).contains(value));
    if value.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::OutOfRange,
            format!(
                "`{name}` must be a whole number of bytes from {MIN_REQUEST_BYTES} (1 KiB) to \
                 {MAX_REQUEST_BYTES} (1 GiB)"
            ),
        );
    }
    value
}

/// A number of connections, from 1 to [`MAX_CONNECTIONS`].
pub(super) fn connections(
    raw: Option<&Spanned<Whole>>,
    name: &str,
    out: &mut Findings,
) -> Option<u32> {
    let raw = raw?;
    let value = raw
        .get_ref()
        .0
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| (1..=MAX_CONNECTIONS).contains(value));
    if value.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::OutOfRange,
            format!("`{name}` must be a whole number of connections from 1 to {MAX_CONNECTIONS}"),
        );
    }
    value
}

/// A whole number of milliseconds, from 1 to [`MAX_MILLIS`].
pub(super) fn millis(raw: Option<&Spanned<Whole>>, name: &str, out: &mut Findings) -> Option<u64> {
    let raw = raw?;
    let value = raw
        .get_ref()
        .0
        .and_then(|value| u64::try_from(value).ok())
        .filter(|value| (1..=MAX_MILLIS).contains(value));
    if value.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::OutOfRange,
            format!(
                "`{name}` must be a whole number of milliseconds from 1 to {MAX_MILLIS} (24 hours)"
            ),
        );
    }
    value
}

/// A whole number of seconds, from 1 to [`MAX_SECONDS`].
pub(super) fn seconds(raw: Option<&Spanned<Whole>>, name: &str, out: &mut Findings) -> Option<u32> {
    let raw = raw?;
    let value = raw
        .get_ref()
        .0
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| (1..=MAX_SECONDS).contains(value));
    if value.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::OutOfRange,
            format!(
                "`{name}` must be a whole number of seconds from 1 to {MAX_SECONDS} (24 hours)"
            ),
        );
    }
    value
}

/// A count, from 1 to [`MAX_COUNT`].
pub(super) fn count(raw: Option<&Spanned<Whole>>, name: &str, out: &mut Findings) -> Option<u32> {
    count_from(1, raw, name, out)
}

/// A count, from `lowest` to [`MAX_COUNT`].
pub(super) fn count_from(
    lowest: u32,
    raw: Option<&Spanned<Whole>>,
    name: &str,
    out: &mut Findings,
) -> Option<u32> {
    let raw = raw?;
    let value = raw
        .get_ref()
        .0
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| (lowest..=MAX_COUNT).contains(value));
    if value.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::OutOfRange,
            format!("`{name}` must be a whole number from {lowest} to {MAX_COUNT}"),
        );
    }
    value
}

/// A share in percent, from 1 to 100.
pub(super) fn percent(raw: Option<&Spanned<Whole>>, name: &str, out: &mut Findings) -> Option<u8> {
    let raw = raw?;
    let value = raw
        .get_ref()
        .0
        .and_then(|value| u8::try_from(value).ok())
        .filter(|value| (1..=100).contains(value));
    if value.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::OutOfRange,
            format!("`{name}` must be a whole number from 1 to 100"),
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
    pub raw: Option<&'a Spanned<Whole>>,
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

/// Why a target or a credential may not be written twice.
pub(super) const DOUBLE_SHARE: &str =
    "an entry written twice would get a double share of the requests";

/// Records a finding for each item of `items` that an earlier item equals,
/// at the place of the later one. Each item comes with the byte offset it is
/// written at. `list` names the list, for example `` `credentials` ``, and
/// `why` says why an entry may not be written twice. The finding does not
/// repeat the item.
pub(super) fn no_duplicates<T: PartialEq>(
    items: &[(usize, T)],
    list: &str,
    why: &str,
    out: &mut Findings,
) {
    for (index, (at, item)) in items.iter().enumerate() {
        if items[..index].iter().any(|(_, earlier)| earlier == item) {
            out.push(
                *at,
                ConfigErrorKind::Duplicate,
                format!("this entry is already in {list}; {why}"),
            );
        }
    }
}
