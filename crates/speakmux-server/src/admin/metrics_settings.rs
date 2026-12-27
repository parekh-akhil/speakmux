//! `GET /admin/api/metrics`: whether the gateway counts for the owner's own
//! monitoring, who may read the numbers and where they are sent
//! ([`crate::metrics`]).

use axum::Json;
use axum::extract::State;
use serde::Serialize;
use speakmux_core::config::OtlpConfig;
use utoipa::ToSchema;

use crate::app::AppState;
use crate::metrics::METRICS;
use crate::metrics::otlp::Outcome;

/// The owner's own monitoring.
#[derive(Debug, Serialize, ToSchema)]
pub struct MetricsSettings {
    /// Whether it is on.
    pub enabled: bool,
    /// The path a monitoring tool reads the numbers at.
    pub path: &'static str,
    /// Where the key is that reading them takes, `env:NAME` or
    /// `secret:NAME`. Null when only this computer is answered.
    pub key: Option<String>,
    /// Where the numbers are sent. Null when they are not sent.
    pub otlp: Option<OtlpItem>,
}

/// Where the numbers are sent over OpenTelemetry. Never a header's value.
#[derive(Debug, Serialize, ToSchema)]
pub struct OtlpItem {
    /// The address, which holds no key.
    pub endpoint: String,
    /// How often, in seconds.
    pub interval_seconds: u32,
    /// `cumulative` or `delta`.
    pub temporality: &'static str,
    /// The names of the headers that go with them.
    pub headers: Vec<String>,
    /// When they last arrived, in seconds since 1970.
    pub arrived_at: Option<u64>,
    /// Why the last sending did not arrive, when it did not.
    pub problem: Option<String>,
}

/// The owner's own monitoring.
#[utoipa::path(
    get,
    path = "/metrics",
    tag = "gateway",
    responses((status = 200, description = "Whether the gateway counts, who may read it and where it is sent", body = MetricsSettings))
)]
pub(crate) async fn metrics_settings(State(state): State<AppState>) -> Json<MetricsSettings> {
    let settings = &state.config().metrics;
    let outcome = state
        .metrics()
        .map(|(metrics, _)| metrics.push().outcome())
        .unwrap_or_default();
    Json(MetricsSettings {
        enabled: settings.enabled,
        path: METRICS,
        key: settings.key.as_ref().map(ToString::to_string),
        otlp: settings.otlp.as_ref().map(|otlp| item(otlp, outcome)),
    })
}

fn item(otlp: &OtlpConfig, outcome: Outcome) -> OtlpItem {
    OtlpItem {
        endpoint: otlp.endpoint.to_string(),
        interval_seconds: otlp.interval_seconds,
        temporality: otlp.temporality.name(),
        headers: otlp.headers.keys().cloned().collect(),
        arrived_at: outcome.arrived_at,
        problem: outcome.problem,
    }
}
