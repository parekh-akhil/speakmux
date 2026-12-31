//! The numbers: what a request adds to them, the text Prometheus reads, and
//! the message a collector is sent, read back with OpenTelemetry's own
//! package.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use axum::http::{HeaderMap, HeaderValue};
use opentelemetry_proto::tonic::collector::metrics::v1::ExportMetricsServiceRequest;
use opentelemetry_proto::tonic::common::v1::{KeyValue, any_value};
use opentelemetry_proto::tonic::metrics::v1::{metric, number_data_point};
use prost::Message as _;
use speakmux_core::config::Temporality;
use speakmux_core::speech::http_client;
use speakmux_store::usage::{Attempt, OK, Request};
use url::Url;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::otlp::Target;
use super::*;
use crate::realtime::Places;

/// A request for speech that groq answered after deepgram had failed.
pub(crate) fn entry() -> Entry {
    let attempt = |target: &str, outcome: &str, latency_ms| Attempt {
        target: target.to_owned(),
        outcome: outcome.to_owned(),
        latency_ms,
        provider_status: None,
    };
    Entry {
        request: Request {
            at: 1,
            source: "app".to_owned(),
            side: "tts".to_owned(),
            model: "speak".to_owned(),
            route: Some("speak".to_owned()),
            service: Some("groq".to_owned()),
            answered_model: Some("canopylabs/orpheus".to_owned()),
            outcome: OK.to_owned(),
            status: 200,
            latency_ms: 1_200,
            streamed: Some("provider".to_owned()),
            live: false,
            first_ms: Some(300),
            audio_seconds: Some(3.5),
            characters: Some(40),
            language: Some("zq-language".to_owned()),
            cost_usd: Some(0.25),
            price_as_of: None,
            cost_basis: None,
            inr_per_usd: None,
            price_from: None,
            billed_usd: None,
            billed: None,
            app_key: Some(7),
            app: Some("zq-app".to_owned()),
        },
        attempts: vec![
            attempt("local/model", "unsupported_voice", 0),
            attempt("deepgram/aura-2", "provider_quota", 200),
            attempt("groq/canopylabs/orpheus", OK, 1_000),
        ],
        calls: Vec::new(),
    }
}

fn text_of(metrics: &Metrics) -> String {
    text::text(&metrics.snapshot(Now::default()))
}

/// The lines of `text` that are numbers, without the buckets.
fn numbers(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.contains("_bucket{"))
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_request_adds_to_each_number_once() {
    let metrics = Metrics::default();

    metrics.speech(&entry(), Some("speak"));
    metrics.response("/v1/audio/speech", 200);

    let version = env!("CARGO_PKG_VERSION");
    let groq = "provider=\"groq\",model=\"canopylabs/orpheus\"";
    let expected = [
        format!("speakmux_requests_total{{side=\"tts\",route=\"speak\",{groq},outcome=\"ok\",source=\"app\"}} 1"),
        "speakmux_request_duration_seconds_sum{side=\"tts\",route=\"speak\"} 1.2".to_owned(),
        "speakmux_request_duration_seconds_count{side=\"tts\",route=\"speak\"} 1".to_owned(),
        format!("speakmux_first_output_seconds_sum{{side=\"tts\",{groq}}} 0.3"),
        format!("speakmux_first_output_seconds_count{{side=\"tts\",{groq}}} 1"),
        "speakmux_provider_refusals_total{provider=\"local\",model=\"model\",outcome=\"unsupported_voice\"} 1".to_owned(),
        "speakmux_provider_attempts_total{provider=\"deepgram\",model=\"aura-2\",outcome=\"provider_quota\"} 1".to_owned(),
        format!("speakmux_provider_attempts_total{{{groq},outcome=\"ok\"}} 1"),
        "speakmux_provider_attempt_duration_seconds_sum{provider=\"deepgram\",model=\"aura-2\"} 0.2".to_owned(),
        "speakmux_provider_attempt_duration_seconds_count{provider=\"deepgram\",model=\"aura-2\"} 1".to_owned(),
        format!("speakmux_provider_attempt_duration_seconds_sum{{{groq}}} 1"),
        format!("speakmux_provider_attempt_duration_seconds_count{{{groq}}} 1"),
        format!("speakmux_characters_total{{{groq}}} 40"),
        format!("speakmux_estimated_cost_usd_total{{side=\"tts\",{groq}}} 0.25"),
        "speakmux_http_responses_total{path=\"/v1/audio/speech\",status=\"200\"} 1".to_owned(),
        "speakmux_live_sessions 0".to_owned(),
        "speakmux_usage_rows_dropped_total 0".to_owned(),
        format!("speakmux_build_info{{version=\"{version}\"}} 1"),
    ];
    let text = text_of(&metrics);
    assert_eq!(numbers(&text), expected.into_iter().collect());
    for hidden in ["zq-app", "zq-language"] {
        assert!(!text.contains(hidden), "{hidden}");
    }
}

#[test]
fn a_time_counts_under_every_bound_that_is_not_below_it() {
    let metrics = Metrics::default();
    for latency_ms in [100, 101, 200_000] {
        let mut entry = entry();
        entry.request.latency_ms = latency_ms;
        metrics.speech(&entry, Some("speak"));
    }

    let text = text_of(&metrics);

    let under = |bound: &str| {
        let line = format!(
            "speakmux_request_duration_seconds_bucket{{side=\"tts\",route=\"speak\",le=\"{bound}\"}} "
        );
        let found = text.lines().find_map(|text| text.strip_prefix(&line));
        found.unwrap().to_owned()
    };
    assert_eq!(under("0.1"), "1", "a bound counts what equals it");
    assert_eq!(under("0.25"), "2");
    assert_eq!(under("120"), "2");
    assert_eq!(under("+Inf"), "3");
}

#[test]
fn a_live_transcription_has_no_request_time_and_what_nobody_heard_no_audio() {
    let metrics = Metrics::default();
    let mut entry = entry();
    entry.request.live = true;
    entry.request.service = None;
    entry.request.answered_model = None;
    entry.request.outcome = "provider_error".to_owned();

    metrics.speech(&entry, None);

    let text = text_of(&metrics);
    assert!(text.contains(
        "speakmux_requests_total{side=\"tts\",route=\"(unknown)\",outcome=\"provider_error\",source=\"app\"} 1"
    ));
    for absent in ["request_duration", "characters", "estimated_cost"] {
        assert!(!text.contains(absent), "{absent}");
    }
}

#[test]
fn a_label_cannot_break_out_of_its_quotes() {
    let metrics = Metrics::default();
    metrics.response("a\"b\\c\nd", 200);
    assert!(text_of(&metrics).contains("{path=\"a\\\"b\\\\c\\nd\",status=\"200\"} 1\n"));
}

#[test]
fn every_family_has_a_name_of_its_own_and_is_described_once() {
    let names: BTreeSet<_> = FAMILIES.iter().map(Family::prometheus_name).collect();
    assert_eq!(names.len(), FAMILIES.len());
    let metrics = Metrics::default();
    metrics.speech(&entry(), Some("speak"));
    metrics.speech(&entry(), None);
    let text = text_of(&metrics);
    let mut types = BTreeMap::new();
    for line in text.lines().filter(|line| line.starts_with("# TYPE ")) {
        *types.entry(line.to_owned()).or_insert(0) += 1;
    }
    assert!(types.values().all(|times| *times == 1), "{types:?}");
}

#[test]
fn the_page_lists_every_number_with_what_it_says() {
    let page = include_str!("../../../../docs/monitoring.md").replace("\r\n", "\n");
    for family in FAMILIES {
        let row = format!("| `{}` |", family.prometheus_name());
        assert!(page.contains(&row), "docs/monitoring.md has no row {row}");
    }
}

/// The dashboard and the alerts ask only for numbers there are.
#[test]
fn the_dashboard_and_the_alerts_name_numbers_that_exist() {
    let dashboard = include_str!("../../../../docs/monitoring/grafana-dashboard.json");
    let alerts = include_str!("../../../../docs/monitoring/prometheus-alerts.yml");
    let _: serde_json::Value = serde_json::from_str(dashboard).unwrap();
    let known: BTreeSet<_> = FAMILIES.iter().map(Family::prometheus_name).collect();
    for file in [dashboard, alerts] {
        let mut found = 0;
        for word in file.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
            if word.starts_with("speakmux_") {
                let name = word.strip_suffix("_bucket").unwrap_or(word);
                assert!(known.contains(name), "{word}");
                found += 1;
            }
        }
        assert!(found > 5);
    }
}

/// The labels of a point, by name.
fn labels(attributes: &[KeyValue]) -> BTreeMap<String, String> {
    let text = |value: &KeyValue| match value.value.as_ref().unwrap().value.as_ref().unwrap() {
        any_value::Value::StringValue(text) => text.clone(),
        other => panic!("{other:?}"),
    };
    attributes
        .iter()
        .map(|value| (value.key.clone(), text(value)))
        .collect()
}

/// Every count of a sending, by its name and labels, with its unit left out.
fn counts(sent: &ExportMetricsServiceRequest) -> BTreeMap<String, f64> {
    let mut counts = BTreeMap::new();
    for metric in &sent.resource_metrics[0].scope_metrics[0].metrics {
        let Some(metric::Data::Sum(sum)) = &metric.data else {
            continue;
        };
        assert!(sum.is_monotonic);
        for point in &sum.data_points {
            let Some(number_data_point::Value::AsDouble(value)) = point.value else {
                panic!("not a double");
            };
            let labels = labels(&point.attributes);
            let labels: Vec<_> = labels.values().cloned().collect();
            counts.insert(format!("{} {}", metric.name, labels.join(" ")), value);
        }
    }
    counts
}

/// A collector, and the sendings it got.
struct Collector(MockServer);

impl Collector {
    async fn start(status: u16) -> Self {
        let server = MockServer::start().await;
        let collector = Self(server);
        collector.answers(status).await;
        collector
    }

    async fn answers(&self, status: u16) {
        self.0.reset().await;
        Mock::given(method("POST"))
            .and(path("/v1/metrics"))
            .and(header("content-type", "application/x-protobuf"))
            .and(header("api-key", "zq-monitoring-key"))
            .respond_with(ResponseTemplate::new(status))
            .mount(&self.0)
            .await;
    }

    fn target(&self, temporality: Temporality) -> Target {
        let mut headers = HeaderMap::new();
        headers.insert("api-key", HeaderValue::from_static("zq-monitoring-key"));
        Target {
            http: http_client().unwrap(),
            address: Url::parse(&format!("{}/v1/metrics", self.0.uri())).unwrap(),
            headers,
            interval: Duration::from_secs(3_600),
            temporality,
            sessions: Places::default(),
            usage: None,
        }
    }

    async fn last(&self) -> ExportMetricsServiceRequest {
        let requests = self.0.received_requests().await.unwrap();
        ExportMetricsServiceRequest::decode(requests.last().unwrap().body.as_slice()).unwrap()
    }
}

#[tokio::test]
async fn opentelemetry_reads_what_is_sent() {
    let collector = Collector::start(200).await;
    let metrics = Metrics::default();
    metrics.speech(&entry(), Some("speak"));
    metrics.send_to(Some(collector.target(Temporality::Cumulative)));

    metrics.send_last().await;

    let sent = collector.last().await;
    let resource = labels(
        &sent.resource_metrics[0]
            .resource
            .as_ref()
            .unwrap()
            .attributes,
    );
    assert_eq!(resource["service.name"], "speakmux");
    assert_eq!(resource["service.version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(resource["service.instance.id"].len(), 32);
    let scope = &sent.resource_metrics[0].scope_metrics[0];
    assert_eq!(scope.scope.as_ref().unwrap().name, "speakmux");
    let find = |name: &str| {
        let found = scope.metrics.iter().find(|metric| metric.name == name);
        found.unwrap_or_else(|| panic!("no {name}"))
    };
    let requests = find("speakmux.requests");
    let Some(metric::Data::Sum(sum)) = &requests.data else {
        panic!("not a sum");
    };
    assert_eq!(sum.aggregation_temporality, 2, "cumulative");
    let point = &sum.data_points[0];
    assert_eq!(point.value, Some(number_data_point::Value::AsDouble(1.0)));
    assert!(point.start_time_unix_nano > 1_600_000_000_000_000_000);
    assert!(point.time_unix_nano >= point.start_time_unix_nano);
    assert_eq!(
        labels(&point.attributes),
        [
            ("side", "tts"),
            ("route", "speak"),
            ("provider", "groq"),
            ("model", "canopylabs/orpheus"),
            ("outcome", "ok"),
            ("source", "app"),
        ]
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .into()
    );
    let times = find("speakmux.request.duration");
    assert_eq!(times.unit, "s");
    let Some(metric::Data::Histogram(histogram)) = &times.data else {
        panic!("not a histogram");
    };
    let point = &histogram.data_points[0];
    assert_eq!((point.count, point.sum), (1, Some(1.2)));
    assert_eq!(point.explicit_bounds.len() + 1, point.bucket_counts.len());
    assert_eq!(point.explicit_bounds[4], 2.5);
    assert_eq!(point.bucket_counts[4], 1, "1.2 seconds is under 2.5");
    let Some(metric::Data::Gauge(gauge)) = &find("speakmux.live_sessions").data else {
        panic!("not a gauge");
    };
    assert_eq!(gauge.data_points.len(), 1);
    assert!(metrics.push().outcome().arrived_at.is_some());
}

#[tokio::test]
async fn delta_sends_what_was_added_since_the_last_that_arrived() {
    let collector = Collector::start(200).await;
    let metrics = Metrics::default();
    metrics.send_to(Some(collector.target(Temporality::Delta)));
    let answers = |sent: &ExportMetricsServiceRequest| {
        let counts = counts(sent);
        counts.get("speakmux.http.responses /health 200").copied()
    };

    metrics.response("/health", 200);
    metrics.send_last().await;
    let first = collector.last().await;
    assert_eq!(answers(&first), Some(1.0));

    // One that is lost is in the next.
    collector.answers(503).await;
    metrics.response("/health", 200);
    metrics.send_last().await;
    let problem = metrics.push().outcome().problem;
    assert_eq!(problem.as_deref(), Some("it answered with status 503"));

    collector.answers(200).await;
    metrics.response("/health", 200);
    metrics.send_last().await;
    assert_eq!(answers(&collector.last().await), Some(2.0));
    assert_eq!(metrics.push().outcome().problem, None);

    metrics.send_last().await;
    assert_eq!(answers(&collector.last().await), None, "nothing was added");
}

#[tokio::test]
async fn what_failed_is_said_without_the_address() {
    let metrics = Metrics::default();
    let collector = Collector::start(200).await;
    let mut target = collector.target(Temporality::Cumulative);
    // A port nothing listens on.
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    target.address = Url::parse(&format!("http://127.0.0.1:{port}/zq-path/v1/metrics")).unwrap();
    metrics.send_to(Some(target));

    metrics.send_last().await;

    let outcome = metrics.push().outcome();
    assert_eq!(outcome.problem.as_deref(), Some("it could not be reached"));
    assert_eq!(outcome.arrived_at, None);
}

#[tokio::test(start_paused = true)]
async fn the_task_ends_when_the_numbers_are_sent_nowhere() {
    let metrics = Metrics::default();
    let weak = std::sync::Arc::downgrade(&metrics.0);
    let target = {
        let mut target = Collector::start(200).await.target(Temporality::Delta);
        target.interval = Duration::from_secs(5);
        target
    };
    metrics.send_to(Some(target));
    metrics.send_to(None);
    drop(metrics);

    tokio::time::sleep(Duration::from_secs(20)).await;

    assert!(weak.upgrade().is_none());
}

#[test]
fn only_what_the_gateway_refused_itself_is_no_try() {
    let metrics = Metrics::default();
    let mut entry = entry();
    let attempt = |outcome: &str, latency_ms, provider_status| Attempt {
        target: "zq/model".to_owned(),
        outcome: outcome.to_owned(),
        latency_ms,
        provider_status,
    };
    entry.attempts = vec![
        attempt("input_too_large", 0, None),
        // A server on this computer that is down answers in no time.
        attempt("provider_error", 0, None),
        attempt("input_too_large", 12, None),
        attempt("input_too_large", 0, Some(413)),
    ];

    metrics.speech(&entry, Some("speak"));

    let text = text_of(&metrics);
    let count = |family: &str, outcome: &str| {
        let start = format!(
            "speakmux_provider_{family}_total{{provider=\"zq\",model=\"model\",outcome=\"{outcome}\"}} "
        );
        text.lines()
            .find_map(|line| line.strip_prefix(&start).map(str::to_owned))
    };
    assert_eq!(count("refusals", "input_too_large").as_deref(), Some("1"));
    assert_eq!(count("attempts", "input_too_large").as_deref(), Some("2"));
    assert_eq!(count("attempts", "provider_error").as_deref(), Some("1"));
    assert_eq!(count("refusals", "provider_error"), None);
}

#[tokio::test]
async fn delta_sends_nothing_twice_to_a_target_that_is_set_again() {
    let collector = Collector::start(200).await;
    let metrics = Metrics::default();
    metrics.send_to(Some(collector.target(Temporality::Delta)));
    metrics.response("/health", 200);
    metrics.send_last().await;

    metrics.send_to(None);
    metrics.response("/health", 200);
    metrics.send_to(Some(collector.target(Temporality::Delta)));
    metrics.send_last().await;

    let sent = counts(&collector.last().await);
    assert_eq!(sent["speakmux.http.responses /health 200"], 1.0);
}

#[tokio::test]
async fn two_sendings_at_once_count_nothing_twice() {
    let collector = Collector::start(200).await;
    let metrics = Metrics::default();
    metrics.send_to(Some(collector.target(Temporality::Delta)));
    metrics.response("/health", 200);

    tokio::join!(metrics.send_last(), metrics.send_last());

    let requests = collector.0.received_requests().await.unwrap();
    let total: f64 = requests
        .iter()
        .map(|request| ExportMetricsServiceRequest::decode(request.body.as_slice()).unwrap())
        .filter_map(|sent| {
            counts(&sent)
                .get("speakmux.http.responses /health 200")
                .copied()
        })
        .sum();
    assert_eq!((requests.len(), total), (2, 1.0));
}

#[tokio::test]
async fn a_collector_that_does_not_answer_does_not_hold_up_the_end() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(60)))
        .mount(&server)
        .await;
    let metrics = Metrics::default();
    metrics.send_to(Some(Collector(server).target(Temporality::Cumulative)));
    let began = std::time::Instant::now();

    metrics.send_last().await;

    let took = began.elapsed();
    assert!(
        took < otlp::LAST_TIMEOUT + Duration::from_secs(1),
        "{took:?}"
    );
}

#[tokio::test]
async fn a_shorter_interval_does_not_wait_for_the_end_of_the_longer_one() {
    let collector = Collector::start(200).await;
    let metrics = Metrics::default();
    metrics.send_to(Some(collector.target(Temporality::Cumulative)));
    tokio::time::sleep(Duration::from_millis(50)).await;
    let mut target = collector.target(Temporality::Cumulative);
    target.interval = Duration::from_millis(100);
    metrics.send_to(Some(target));

    let arrived = async {
        while metrics.push().outcome().arrived_at.is_none() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), arrived)
        .await
        .unwrap();
}
