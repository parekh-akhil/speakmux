//! Usage counts for the speakmux project: `[telemetry]` (decision record
//! 0019).
//!
//! While the owner has them on, the gateway sends one [`Report`] a week to
//! the project: which version runs on which kind of system, which kinds of
//! provider answered and about how many requests there were. The report has
//! no number that is the same twice, so that two reports of one gateway
//! cannot be told from those of two. While they are off nothing is made,
//! kept or sent.
//!
//! # Where the counts come from
//!
//! From the usage log, which the gateway keeps for its owner anyway; nothing
//! more is counted. Without it, or when it keeps rows for less than
//! [`KEPT_DAYS`], no report can be made and none is sent.
//!
//! # When a report goes
//!
//! A report is about a whole week that has ended, from Monday to Monday in
//! UTC, all of it after the counts were turned on. It goes at a random time
//! of the week after, so that many gateways do not come at once and the time
//! says nothing. A report that does not arrive is tried again every
//! [`RETRY`] until that week has ended, and then dropped.

mod report;
mod send;
#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use speakmux_core::config::{Config, SecretSource};
use tokio::sync::Notify;
use url::Url;

pub use report::{FORMAT, Report, WEEK};
pub(crate) use report::{at_day, planned};
pub(crate) use send::run;
pub use send::{EVERY, RETRY, tick};

/// Where the reports go. `None` until the project has a place for them; a
/// gateway without one sends nothing and does not ask its owner either.
const ADDRESS: Option<&str> = None;

/// The variable that keeps the counts off whatever the settings say, as
/// <https://consoledonottrack.com> proposes it for every program.
pub const DO_NOT_TRACK: &str = "DO_NOT_TRACK";

/// The variable the Docker image of speakmux sets.
const IN_IMAGE: &str = "SPEAKMUX_IMAGE";

/// The variable that names another address in a build for tests.
#[cfg(feature = "fake-addresses")]
const TEST_ADDRESS: &str = "SPEAKMUX_TELEMETRY_ADDRESS";

/// How long the usage log has to keep a row for a report to be whole: the
/// week it is about and the one it is sent in.
pub const KEPT_DAYS: u32 = 14;

/// What the counts go by besides the configuration.
#[derive(Debug, Clone, Default)]
pub(crate) struct Telemetry {
    /// Where the reports go, when this build knows.
    pub address: Option<Url>,
    /// Whether [`DO_NOT_TRACK`] keeps them off.
    pub do_not_track: bool,
    /// Whether this is the Docker image.
    pub docker: bool,
    /// Word to the task that makes the reports.
    word: Arc<Word>,
}

/// What a change of the settings tells the task that makes the reports, which
/// looks only now and then: off and on again between two looks would
/// otherwise go unseen, and the next report be about a time before the last
/// yes.
#[derive(Debug, Default)]
struct Word {
    stopped: AtomicBool,
    wake: Notify,
}

/// Why no report is sent although the counts are on, or could not be if they
/// were.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Held {
    /// This build has no address to send to.
    NoAddress,
    /// The variable [`DO_NOT_TRACK`] is set.
    DoNotTrack,
    /// The usage log is off or keeps too few days.
    NoUsageLog,
}

impl Held {
    /// The name of the reason in the admin API.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::NoAddress => "no_address",
            Self::DoNotTrack => "do_not_track",
            Self::NoUsageLog => "no_usage_log",
        }
    }
}

impl Telemetry {
    /// What this build and `env` say.
    pub(crate) fn of(env: &dyn SecretSource) -> Self {
        let address = ADDRESS.map(str::to_owned);
        #[cfg(feature = "fake-addresses")]
        let address = env.get(TEST_ADDRESS).or(address);
        Self {
            address: address.and_then(|address| Url::parse(&address).ok()),
            do_not_track: env.get(DO_NOT_TRACK).is_some_and(|value| {
                !["", "0", "false"].contains(&value.trim().to_ascii_lowercase().as_str())
            }),
            docker: env.is_set(IN_IMAGE),
            word: Arc::default(),
        }
    }

    /// Whether a gateway with `config` sends reports.
    pub(crate) fn sends(&self, config: &Config) -> bool {
        config.telemetry.enabled && self.held(config).is_none()
    }

    /// Says that the settings that serve now send no reports.
    pub(crate) fn stopped(&self) {
        self.word.stopped.store(true, Ordering::Release);
        self.word.wake.notify_one();
    }

    /// Says it again for the next look, when this one could not note it.
    pub(crate) fn still_stopped(&self) {
        self.word.stopped.store(true, Ordering::Release);
    }

    /// Whether that was said since the last time this was asked.
    pub(crate) fn was_stopped(&self) -> bool {
        self.word.stopped.swap(false, Ordering::AcqRel)
    }

    /// Waits until [`stopped`](Self::stopped) is said.
    pub(crate) async fn told(&self) {
        self.word.wake.notified().await;
    }

    /// Why a gateway with `config` sends no report whatever `[telemetry]`
    /// says.
    pub(crate) fn held(&self, config: &Config) -> Option<Held> {
        if self.address.is_none() {
            Some(Held::NoAddress)
        } else if self.do_not_track {
            Some(Held::DoNotTrack)
        } else if !config.usage.enabled || config.usage.retention_days < KEPT_DAYS {
            Some(Held::NoUsageLog)
        } else {
            None
        }
    }
}
