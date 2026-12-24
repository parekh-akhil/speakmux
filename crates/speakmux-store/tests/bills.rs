//! What a provider billed by day, and the estimates by day in UTC beside it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_store::Store;
use speakmux_store::bills::{DailyBill, DayEstimate};
use speakmux_store::usage::{Entry, OK, Request};

const DAY: u64 = 86_400;
const MONDAY: u64 = 20_000 * DAY;

fn fresh() -> (tempfile::TempDir, Store) {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(&folder.path().join("speakmux.db")).unwrap();
    (folder, store)
}

/// A transcription that `service` answered at `at`, estimated at `usd`.
fn answered(service: &str, at: u64, usd: Option<f64>) -> Entry {
    Entry {
        calls: Vec::new(),
        attempts: Vec::new(),
        request: Request {
            billed: None,
            streamed: None,
            first_ms: None,
            live: false,
            billed_usd: None,
            price_from: None,
            at,
            source: "app".to_owned(),
            side: "stt".to_owned(),
            model: "listen".to_owned(),
            route: Some("listen".to_owned()),
            service: Some(service.to_owned()),
            answered_model: Some("gpt-transcribe".to_owned()),
            outcome: OK.to_owned(),
            status: 200,
            latency_ms: 500,
            audio_seconds: Some(60.0),
            characters: None,
            language: None,
            cost_usd: usd,
            price_as_of: None,
            app_key: None,
            app: None,
            cost_basis: None,
            inr_per_usd: None,
        },
    }
}

#[test]
fn a_later_reading_of_a_day_replaces_the_one_before() {
    let (_folder, store) = fresh();
    store
        .keep_daily_bills("openai", &[(MONDAY, 0.1), (MONDAY + DAY, 0.2)], 100)
        .unwrap();
    store
        .keep_daily_bills(
            "openai",
            &[(MONDAY + DAY, 0.25), (MONDAY + 2 * DAY, f64::NAN)],
            200,
        )
        .unwrap();

    let bills = store
        .daily_bills("openai", MONDAY, MONDAY + 7 * DAY)
        .unwrap();

    assert_eq!(
        bills,
        [
            DailyBill {
                kind: "openai".to_owned(),
                day: MONDAY,
                usd: 0.1,
                read_at: 100
            },
            DailyBill {
                kind: "openai".to_owned(),
                day: MONDAY + DAY,
                usd: 0.25,
                read_at: 200
            },
        ]
    );
    assert_eq!(store.daily_bills("deepgram", 0, u64::MAX >> 1).unwrap(), []);
}

#[test]
fn estimates_are_summed_by_day_in_utc_for_the_services_named() {
    let (_folder, store) = fresh();
    store
        .record(&[
            answered("openai", MONDAY + 10, Some(0.01)),
            answered("openai-backup", MONDAY + DAY - 1, Some(0.02)),
            answered("openai", MONDAY + DAY, None),
            answered("groq", MONDAY + 20, Some(5.0)),
        ])
        .unwrap();
    let services = ["openai".to_owned(), "openai-backup".to_owned()];

    let days = store
        .estimates_by_utc_day(&services, MONDAY, MONDAY + 7 * DAY)
        .unwrap();

    assert_eq!(days.len(), 2);
    assert_eq!(days[0].day, MONDAY);
    assert_eq!(days[0].requests, 2);
    assert!((days[0].estimated_usd - 0.03).abs() < 1e-12);
    assert_eq!(
        days[1],
        DayEstimate {
            day: MONDAY + DAY,
            requests: 1,
            estimated_usd: 0.0
        }
    );
    assert_eq!(
        store.estimates_by_utc_day(&[], 0, u64::MAX >> 1).unwrap(),
        []
    );
}

#[test]
fn old_daily_bills_go_with_old_requests() {
    let (_folder, store) = fresh();
    store
        .keep_daily_bills("openai", &[(MONDAY, 0.1), (MONDAY + DAY, 0.2)], 100)
        .unwrap();

    store.prune_usage(MONDAY + DAY).unwrap();

    let bills = store.daily_bills("openai", 0, MONDAY + 7 * DAY).unwrap();
    assert_eq!(bills.len(), 1);
    assert_eq!(bills[0].day, MONDAY + DAY);
}
