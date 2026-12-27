//! The configuration page, `docs/configuration.md`: its tables of the
//! routing sections and of the gateway's own sections list every field with
//! the default the code has.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::config::{
    AdminConfig, AuthConfig, BillingConfig, ChunkingConfig, FallbackConfig, HealthConfig,
    LanguageConfig, LatencyConfig, LocalConfig, MetricsConfig, RetryConfig, ServerConfig,
    StoreConfig, StreamingConfig, TelemetryConfig, UsageConfig, VoicesConfig,
};

const PAGE: &str = include_str!("../../../docs/configuration.md");

/// The first two cells of every row of the table under the heading
/// `### <title>`: a field and its default, as the page shows them.
fn documented(title: &str) -> Vec<(String, String)> {
    let page = PAGE.replace("\r\n", "\n");
    let heading = format!("\n### {title}\n");
    let (_, after) = page
        .split_once(&heading)
        .unwrap_or_else(|| panic!("the page has no heading `### {title}`"));
    let section = after.split("\n#").next().unwrap();
    let cells = |row: &str| {
        let mut cells = row.split('|').skip(1).map(|cell| cell.trim().to_owned());
        (cells.next().unwrap(), cells.next().unwrap())
    };
    section
        .lines()
        .filter(|line| line.starts_with("| `"))
        .map(cells)
        .collect()
}

/// The same two cells built from the code: every field of a section in the
/// order of its declaration, with its default value.
fn built(fields: Vec<(&'static str, String)>) -> Vec<(String, String)> {
    fields
        .into_iter()
        .map(|(name, default)| (format!("`{name}`"), format!("`{default}`")))
        .collect()
}

#[test]
fn the_page_lists_every_routing_field_with_the_default_of_the_code() {
    let sections = [
        ("`[retry]`", RetryConfig::default().fields()),
        ("`[fallback]`", FallbackConfig::default().fields()),
        ("`[health]`", HealthConfig::default().fields()),
        ("`[latency]`", LatencyConfig::default().fields()),
    ];
    for (title, fields) in sections {
        assert_eq!(documented(title), built(fields), "{title}");
    }
}

#[test]
fn the_page_lists_every_gateway_field_with_the_default_of_the_code() {
    let sections = [
        ("`[server]`", ServerConfig::default().fields()),
        ("`[server.auth]`", AuthConfig::default().fields()),
        ("`[chunking]`", ChunkingConfig::default().fields()),
        ("`[streaming]`", StreamingConfig::default().fields()),
        ("`[admin]`", AdminConfig::default().fields()),
        ("`[store]`", StoreConfig::default().fields()),
        ("`[usage]`", UsageConfig::default().fields()),
        ("`[local]`", LocalConfig::default().fields()),
        ("`[billing]`", BillingConfig::default().fields()),
        ("`[metrics]`", MetricsConfig::default().fields()),
        ("`[telemetry]`", TelemetryConfig::default().fields()),
    ];
    for (title, fields) in sections {
        assert_eq!(documented(title), built(fields), "{title}");
    }
}

#[test]
fn the_page_lists_every_voice_and_language_field_with_the_default_of_the_code() {
    let sections = [
        ("`[voices]`", VoicesConfig::default().fields()),
        ("`[language]`", LanguageConfig::default().fields()),
    ];
    for (title, fields) in sections {
        assert_eq!(documented(title), built(fields), "{title}");
    }
}
