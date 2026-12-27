//! `GET /admin/api/telemetry`: the usage counts for the speakmux project,
//! whether they are on, what would be sent and what was sent last
//! ([`crate::telemetry`]).

use axum::Json;
use axum::extract::State;
use serde::Serialize;
use utoipa::ToSchema;

use super::AdminError;
use super::session::blocking;
use crate::app::AppState;
use crate::models::unix_now;
use crate::telemetry::{Report, WEEK, at_day, planned};

/// The usage counts for the speakmux project.
#[derive(Debug, Serialize, ToSchema)]
pub struct TelemetrySettings {
    /// Whether the owner turned them on.
    pub enabled: bool,
    /// Whether the settings say either, so that nobody is asked twice.
    pub decided: bool,
    /// Why no report is sent whatever `enabled` says: `no_address`, this
    /// build does not know where to; `do_not_track`, the variable
    /// `DO_NOT_TRACK` is set; `no_usage_log`, the usage log is off or keeps
    /// fewer than 14 days. Null when nothing is in the way.
    pub held: Option<&'static str>,
    /// Everything a report would say, with the counts of the last seven
    /// days. Its random number is shown as zeros, because none is drawn
    /// before a report is made.
    pub report: Report,
    /// The report that waits to be sent.
    pub next: Option<WaitingReport>,
    /// The last report that arrived.
    pub sent: Option<ArrivedReport>,
}

/// A report that waits to be sent.
#[derive(Debug, Serialize, ToSchema)]
pub struct WaitingReport {
    /// The Monday of the week it is about.
    pub week: String,
    /// When it is sent, or tried again, in seconds since 1970.
    pub due_at: u64,
}

/// A report that arrived.
#[derive(Debug, Serialize, ToSchema)]
pub struct ArrivedReport {
    /// The Monday of the week it was about.
    pub week: String,
    /// When it arrived, in seconds since 1970.
    pub at: u64,
    /// The report, word for word.
    pub report: String,
}

/// The usage counts for the speakmux project.
#[utoipa::path(
    get,
    path = "/telemetry",
    tag = "gateway",
    responses((status = 200, description = "Whether the usage counts are on, what would be sent and what was sent last", body = TelemetrySettings))
)]
pub(crate) async fn telemetry_settings(
    State(state): State<AppState>,
) -> Result<Json<TelemetrySettings>, AdminError> {
    let admin = state.admin().ok_or(AdminError::NotFound)?;
    let now = unix_now();
    let (counts, note) = blocking(admin, move |store| {
        Ok((
            store.counts(now.saturating_sub(WEEK), now + 1)?,
            store.telemetry()?,
        ))
    })
    .await?;
    let config = state.config();
    Ok(Json(TelemetrySettings {
        enabled: config.telemetry.enabled,
        decided: config.telemetry.decided,
        held: state.telemetry().held(config).map(|held| held.name()),
        report: planned(now, &counts, config, state.telemetry()),
        next: note.next.map(|next| WaitingReport {
            week: at_day(next.week),
            due_at: next.due_at,
        }),
        sent: note.sent.map(|sent| ArrivedReport {
            week: at_day(sent.week),
            at: sent.at,
            report: sent.report,
        }),
    }))
}
