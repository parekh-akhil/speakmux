//! What a report says. `docs/telemetry.md` lists the same fields, and a test
//! holds the two together.

use std::collections::BTreeSet;

use serde::Serialize;
use speakmux_core::config::Config;
use speakmux_store::Counts;
use utoipa::ToSchema;

use super::Telemetry;

/// The list of fields that a report follows. A field more is a new format,
/// which is sent only by an owner who agreed to that one.
pub const FORMAT: u32 = 1;

/// The length of a week, in seconds.
pub const WEEK: u64 = 7 * DAY;

const DAY: u64 = 86_400;

/// What stands for the random number in a report that is only shown.
const SHOWN_ONCE: &str = "0000000000000000";

/// One week of one gateway: everything that is sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Report {
    /// The list of fields it follows: [`FORMAT`].
    pub format: u32,
    /// The Monday of the week it is about, as `YYYY-MM-DD`.
    pub week: String,
    /// A random number of this report alone, so that one that comes twice
    /// counts once.
    pub once: String,
    /// The version of speakmux.
    pub version: &'static str,
    /// `linux`, `macos`, `windows` or `other`.
    pub system: &'static str,
    /// `x86_64`, `aarch64` or `other`.
    pub processor: &'static str,
    /// Whether it runs from the Docker image of speakmux.
    pub docker: bool,
    /// Whether this build can run speech models on the computer.
    pub local_speech: bool,
    /// The kinds of provider that answered, never a name the owner chose.
    pub providers: BTreeSet<String>,
    /// How many requests for speech to text, as a step.
    pub stt: &'static str,
    /// How many requests for text to speech, as a step.
    pub tts: &'static str,
    /// How many live transcriptions, as a step.
    pub live: &'static str,
}

impl Report {
    /// The report of the week that starts at `week`, with `counts` of it.
    pub(crate) fn new(
        week: u64,
        once: String,
        counts: &Counts,
        config: &Config,
        telemetry: &Telemetry,
    ) -> Self {
        // An entry that was removed since has no kind any more. It is left
        // out, because its name is the owner's.
        let kinds = counts
            .services
            .iter()
            .filter_map(|service| config.providers.get(service))
            .map(|entry| entry.kind.clone());
        Self {
            format: FORMAT,
            week: at_day(week),
            once,
            version: env!("CARGO_PKG_VERSION"),
            system: known(std::env::consts::OS, &["linux", "macos", "windows"]),
            processor: known(std::env::consts::ARCH, &["x86_64", "aarch64"]),
            docker: telemetry.docker,
            local_speech: speakmux_local::library().is_some(),
            providers: kinds.collect(),
            stt: step(counts.stt),
            tts: step(counts.tts),
            live: step(counts.live),
        }
    }

    /// The report as it is sent and shown.
    pub(crate) fn text(&self) -> String {
        // A struct of texts, numbers and truths cannot fail to be written.
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

/// What a report about the seven days before `now` would say, to be shown:
/// the counts of `counts`, under the week that `now` is in and with zeros
/// for the random number, which none is drawn for.
pub(crate) fn planned(now: u64, counts: &Counts, config: &Config, telemetry: &Telemetry) -> Report {
    let once = SHOWN_ONCE.to_owned();
    Report::new(monday(now), once, counts, config, telemetry)
}

/// The start of the week that `at` is in: a Monday at midnight in UTC.
pub(super) fn monday(at: u64) -> u64 {
    // The first day of 1970 was a Thursday, three days after a Monday.
    at.saturating_sub((at + 3 * DAY) % WEEK)
}

/// The day of `at` in UTC, as `YYYY-MM-DD`.
pub(crate) fn at_day(at: u64) -> String {
    jiff::Timestamp::from_second(i64::try_from(at).unwrap_or(i64::MAX))
        .map(|time| jiff::tz::Offset::UTC.to_datetime(time).date().to_string())
        .unwrap_or_default()
}

/// `count` as one of six steps, so that no exact number leaves.
pub(super) fn step(count: u64) -> &'static str {
    match count {
        0 => "0",
        1..=9 => "1-9",
        10..=99 => "10-99",
        100..=999 => "100-999",
        1_000..=9_999 => "1000-9999",
        _ => "10000+",
    }
}

/// `name` when it is one of `names`, else `other`.
fn known(name: &'static str, names: &[&'static str]) -> &'static str {
    if names.contains(&name) { name } else { "other" }
}
