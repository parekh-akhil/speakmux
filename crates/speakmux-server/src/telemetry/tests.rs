//! The usage counts: what a report says and never says, when one goes, and
//! that nothing goes while they are off.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use speakmux_core::config::{ConfigFiles, SecretsFile};
use speakmux_store::{Store, TelemetryNote};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::report::{monday, step};
use super::*;
use crate::admin::Admin;
use crate::live::{LeftOut, Live, Reload};
use crate::metrics::tests::entry;
use crate::{AppState, ConfigFile, check};

const DAY: u64 = 86_400;
const HOUR: u64 = 3_600;

/// A Monday at midnight in UTC: 11 January 2027.
const MONDAY: u64 = 1_799_625_600;

/// Settings whose names no report may hold.
const SETTINGS: &str = "[server]\nlisten = \"127.0.0.1:0\"\n[server.auth]\nenabled = false\n\
                        [providers.zq-mine]\nkind = \"groq\"\ncredentials = [\"env:ZQ_KEY\"]\n\
                        [providers.zq-server]\nkind = \"openai_compatible\"\n\
                        base_url = \"http://zq-host.example/v1\"\ncredentials = [\"env:ZQ_KEY\"]\n";

const ON: &str = "[telemetry]\nenabled = true\n";

/// The project's end: a server that answers `status`.
async fn project(status: u16) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/report"))
        .and(header("content-type", "application/json"))
        .respond_with(ResponseTemplate::new(status))
        .mount(&server)
        .await;
    server
}

struct Gateway {
    state: AppState,
    folder: tempfile::TempDir,
}

impl Gateway {
    /// A gateway with `extra` in its settings whose reports go to `project`.
    async fn new(extra: &str, project: &MockServer) -> Self {
        let address = format!("{}/v1/report", project.uri());
        let telemetry = Telemetry {
            address: Some(address.parse().unwrap()),
            ..Telemetry::default()
        };
        Self::with(extra, telemetry, tempfile::tempdir().unwrap()).await
    }

    async fn with(extra: &str, telemetry: Telemetry, folder: tempfile::TempDir) -> Self {
        let text = format!("{SETTINGS}{extra}");
        let file = ConfigFile {
            text: &text,
            name: "config.toml",
        };
        let env = BTreeMap::from([("ZQ_KEY".to_owned(), "zq-secret".to_owned())]);
        let store = Store::open(&folder.path().join("speakmux.db")).unwrap();
        let state = check(file, &env)
            .unwrap()
            .with_telemetry(telemetry)
            .with_admin(Admin::open(store, false, None).unwrap().admin)
            .ready()
            .await
            .unwrap();
        Self { state, folder }
    }

    fn store(&self) -> std::sync::Arc<Store> {
        self.state.admin().unwrap().store()
    }

    fn note(&self) -> TelemetryNote {
        self.store().telemetry().unwrap()
    }

    /// Keeps `count` requests of `side` that `service` answered at `at`.
    fn used(&self, at: u64, side: &str, live: bool, service: &str, count: usize) {
        let mut entry = entry();
        entry.request.at = at;
        entry.request.side = side.to_owned();
        entry.request.live = live;
        entry.request.service = Some(service.to_owned());
        self.store().record(&vec![entry; count]).unwrap();
    }

    /// Looks every quarter of an hour from `from` on and before `to`.
    async fn look(&self, from: u64, to: u64) {
        let mut now = from;
        while now < to {
            tick(&self.state, now).await.unwrap();
            now += EVERY.as_secs();
        }
    }
}

/// The reports `project` was sent.
async fn received(project: &MockServer) -> Vec<Value> {
    let requests = project.received_requests().await.unwrap();
    requests
        .iter()
        .map(|request| serde_json::from_slice(&request.body).unwrap())
        .collect()
}

#[tokio::test]
async fn one_report_goes_for_each_whole_week_and_says_only_what_is_listed() {
    let project = project(204).await;
    let gateway = Gateway::new(ON, &project).await;
    let week = MONDAY + 7 * DAY;
    // The week in which they are turned on is not reported.
    gateway.used(MONDAY + 3 * DAY, "tts", false, "zq-mine", 5);
    gateway.used(week, "tts", false, "zq-mine", 12);
    gateway.used(week + 7 * DAY - 1, "stt", false, "zq-server", 1);
    gateway.used(week + DAY, "stt", true, "zq-gone", 3);

    gateway.look(MONDAY + 2 * DAY, week + 7 * DAY).await;
    assert_eq!(received(&project).await, [] as [Value; 0]);

    gateway.look(week + 7 * DAY, week + 14 * DAY).await;
    let reports = received(&project).await;
    assert_eq!(reports.len(), 1);
    let once = reports[0]["once"].as_str().unwrap();
    assert_eq!(once.len(), 16);
    assert_eq!(
        reports[0],
        json!({
            "format": 1,
            "week": "2027-01-18",
            "once": once,
            "version": env!("CARGO_PKG_VERSION"),
            "system": std::env::consts::OS,
            "processor": std::env::consts::ARCH,
            "docker": false,
            "local_speech": speakmux_local::library().is_some(),
            "providers": ["groq", "openai_compatible"],
            "stt": "1-9",
            "tts": "10-99",
            "live": "1-9",
        })
    );
    assert!(!reports[0].to_string().contains("zq-"));
    let sent = gateway.note().sent.unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&sent.report).unwrap(),
        reports[0]
    );

    // The next week is a report of its own, with nothing of the last one's.
    gateway.look(week + 14 * DAY, week + 21 * DAY).await;
    let reports = received(&project).await;
    assert_eq!(reports.len(), 2);
    assert_eq!(reports[1]["week"], "2027-01-25");
    assert_eq!(reports[1]["tts"], "0");
    assert_ne!(reports[1]["once"], reports[0]["once"]);
}

#[tokio::test]
async fn while_they_are_off_or_held_nothing_is_kept_or_sent() {
    let project = project(204).await;
    let address: Url = format!("{}/v1/report", project.uri()).parse().unwrap();
    let there = Telemetry {
        address: Some(address),
        ..Telemetry::default()
    };
    let refused = Telemetry {
        do_not_track: true,
        ..there.clone()
    };
    let cases = [
        ("", there.clone(), None),
        (ON, Telemetry::default(), Some(Held::NoAddress)),
        (ON, refused, Some(Held::DoNotTrack)),
        (
            "[telemetry]\nenabled = true\n[usage]\nenabled = false\n",
            there.clone(),
            Some(Held::NoUsageLog),
        ),
        (
            "[telemetry]\nenabled = true\n[usage]\nretention_days = 13\n",
            there,
            Some(Held::NoUsageLog),
        ),
    ];
    for (extra, telemetry, held) in cases {
        let gateway = Gateway::with(extra, telemetry, tempfile::tempdir().unwrap()).await;
        assert_eq!(gateway.state.telemetry().held(gateway.state.config()), held);

        gateway.look(MONDAY, MONDAY + 30 * DAY).await;

        assert_eq!(gateway.note(), TelemetryNote::default(), "{extra}");
    }
    assert_eq!(received(&project).await, [] as [Value; 0]);
}

#[tokio::test]
async fn a_report_that_does_not_arrive_is_tried_again_and_dropped_with_its_week() {
    let project = project(503).await;
    let gateway = Gateway::new(ON, &project).await;

    gateway.look(MONDAY, MONDAY + 14 * DAY).await;

    let tries = received(&project).await;
    // It is due within the first five of seven days, and then every six
    // hours.
    assert!((8..=29).contains(&tries.len()), "{}", tries.len());
    assert!(tries.iter().all(|report| *report == tries[0]));
    assert_eq!(gateway.note().sent, None);

    tick(&gateway.state, MONDAY + 14 * DAY).await.unwrap();
    let next = gateway.note().next.unwrap();
    assert_eq!(next.week, MONDAY + 7 * DAY);
    assert_ne!(next.once, tries[0]["once"].as_str().unwrap());
}

#[tokio::test]
async fn turning_them_off_forgets_the_report_that_waits_and_starts_the_weeks_anew() {
    let project = project(204).await;
    let gateway = Gateway::new(ON, &project).await;
    let telemetry = gateway.state.telemetry().clone();
    gateway.look(MONDAY, MONDAY + HOUR).await;
    tick(&gateway.state, MONDAY + 7 * DAY).await.unwrap();
    assert_eq!(gateway.note().since, Some(MONDAY));

    let off = Gateway::with("", telemetry.clone(), gateway.folder).await;
    tick(&off.state, MONDAY + 8 * DAY).await.unwrap();
    let note = off.note();
    assert_eq!((note.since, note.next), (None, None));

    let before = received(&project).await.len();
    let on = Gateway::with(ON, telemetry, off.folder).await;
    on.look(MONDAY + 9 * DAY, MONDAY + 21 * DAY).await;
    assert_eq!(received(&project).await.len(), before);
    on.look(MONDAY + 21 * DAY, MONDAY + 28 * DAY).await;
    let reports = received(&project).await;
    assert_eq!(reports.len(), before + 1);
    assert_eq!(reports.last().unwrap()["week"], "2027-01-25");
}

#[tokio::test]
async fn off_and_on_between_two_looks_starts_the_weeks_anew() {
    let project = project(204).await;
    let first = Gateway::new(ON, &project).await;
    tick(&first.state, MONDAY).await.unwrap();
    tick(&first.state, MONDAY + 7 * DAY).await.unwrap();
    assert_eq!(first.note().since, Some(MONDAY));
    let reload = Reload {
        env: std::sync::Arc::new(BTreeMap::from([(
            "ZQ_KEY".to_owned(),
            "zq-secret".to_owned(),
        )])),
        hook: None,
        left_out: LeftOut::default(),
    };
    let files = ConfigFiles::at(first.folder.path().join("config.toml"));
    let live = Live::new(first.state.clone(), reload, files, "config.toml".to_owned());
    let secrets = SecretsFile::default();

    for extra in ["", ON] {
        let text = format!("{SETTINGS}{extra}");
        let next = live.build(&text, &secrets).await.unwrap();
        live.switch(next);
    }
    tick(&live.state(), MONDAY + 8 * DAY).await.unwrap();

    let note = first.note();
    assert_eq!(note.since, Some(MONDAY + 8 * DAY));
    assert_eq!(note.next, None);
    // Once: the next look goes on from there.
    tick(&live.state(), MONDAY + 9 * DAY).await.unwrap();
    assert_eq!(first.note().since, Some(MONDAY + 8 * DAY));
}

#[tokio::test]
async fn a_clock_that_was_ahead_does_not_stop_the_reports() {
    let project = project(204).await;
    let gateway = Gateway::new(ON, &project).await;
    tick(&gateway.state, MONDAY + 3_650 * DAY).await.unwrap();

    tick(&gateway.state, MONDAY).await.unwrap();

    assert_eq!(gateway.note().since, Some(MONDAY));
}

#[test]
fn a_count_leaves_only_as_a_step() {
    let steps = [0, 1, 9, 10, 99, 100, 999, 1_000, 9_999, 10_000, u64::MAX].map(step);
    assert_eq!(
        steps,
        [
            "0",
            "1-9",
            "1-9",
            "10-99",
            "10-99",
            "100-999",
            "100-999",
            "1000-9999",
            "1000-9999",
            "10000+",
            "10000+"
        ]
    );
}

#[test]
fn a_week_begins_on_monday_in_utc() {
    assert_eq!(at_day(MONDAY), "2027-01-11");
    assert_eq!(monday(MONDAY), MONDAY);
    assert_eq!(monday(MONDAY + 7 * DAY - 1), MONDAY);
    assert_eq!(monday(MONDAY - 1), MONDAY - 7 * DAY);
}

#[test]
fn do_not_track_is_any_value_but_a_no() {
    let of = |value: &str| {
        Telemetry::of(&BTreeMap::from([(
            DO_NOT_TRACK.to_owned(),
            value.to_owned(),
        )]))
        .do_not_track
    };
    for value in ["1", "true", "yes", " 1 "] {
        assert!(of(value), "{value}");
    }
    for value in ["", "0", "false", "False"] {
        assert!(!of(value), "{value}");
    }
}

/// The page is what an owner agrees to, so it has every field and no other.
#[test]
fn the_page_lists_every_field_of_a_report() {
    let page = include_str!("../../../../docs/telemetry.md").replace("\r\n", "\n");
    let (_, table) = page.split_once("| Field | What it is |").unwrap();
    let listed: BTreeSet<&str> = table
        .lines()
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .flat_map(|line| line.split('|').nth(1).unwrap().split(','))
        .map(|name| name.trim().trim_matches('`'))
        .collect();
    let (_, example) = page.split_once("```json\n").unwrap();
    let (example, _) = example.split_once("```").unwrap();
    let example: Value = serde_json::from_str(example).unwrap();
    let text = SETTINGS;
    let config = speakmux_core::config::load(text, "config.toml").unwrap();
    let shown = planned(MONDAY, &Default::default(), &config, &Telemetry::default());
    let sent = serde_json::to_value(shown).unwrap();

    let fields: BTreeSet<&str> = sent
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let of_example: BTreeSet<&str> = example
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(listed, fields);
    assert_eq!(of_example, fields);
    assert_eq!(example["format"], FORMAT);
}

/// The program that receives the reports takes exactly what a gateway sends.
#[test]
fn the_receiver_knows_every_value_a_gateway_sends() {
    let lists: Value =
        serde_json::from_str(include_str!("../../../../counts/src/fields.json")).unwrap();
    let kinds = speakmux_providers::registry::kinds();
    let steps = [0, 1, 10, 100, 1_000, 10_000].map(step);
    assert_eq!(lists["providers"], json!(kinds));
    assert_eq!(lists["steps"], json!(steps));
    assert_eq!(lists["format"], json!([FORMAT]));
}
