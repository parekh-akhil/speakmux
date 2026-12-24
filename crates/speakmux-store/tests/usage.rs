//! The usage log: keeping requests, removing old ones, Activity and Usage.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_store::Store;
use speakmux_store::usage::{
    Attempt, CLIENT_CLOSED, Entry, Filter, MAX_PAGE, OK, Request, STREAM_BROKEN,
};

fn fresh() -> (tempfile::TempDir, Store) {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(&folder.path().join("speakmux.db")).unwrap();
    (folder, store)
}

/// A transcription that `groq` answered at `at`, after `busy` failed.
fn answered(at: u64) -> Entry {
    Entry {
        calls: Vec::new(),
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
            model: "everyday-listening".to_owned(),
            route: Some("everyday-listening".to_owned()),
            service: Some("groq".to_owned()),
            answered_model: Some("whisper-large-v3-turbo".to_owned()),
            outcome: OK.to_owned(),
            status: 200,
            latency_ms: 840,
            audio_seconds: Some(90.0),
            characters: None,
            language: Some("hi".to_owned()),
            cost_usd: Some(0.001),
            price_as_of: Some("2026-12-11".to_owned()),
            app_key: None,
            app: Some("SPEAKMUX_KEY".to_owned()),
            cost_basis: Some("length".to_owned()),
            inr_per_usd: Some(92.37),
        },
        attempts: vec![
            Attempt {
                target: "busy/whisper-small".to_owned(),
                outcome: "provider_quota".to_owned(),
                latency_ms: 12,
                provider_status: Some(429),
            },
            Attempt {
                target: "groq/whisper-large-v3-turbo".to_owned(),
                outcome: OK.to_owned(),
                latency_ms: 820,
                provider_status: None,
            },
        ],
    }
}

/// A synthesis from the playground at `at` that no service answered.
fn failed(at: u64) -> Entry {
    Entry {
        calls: Vec::new(),
        request: Request {
            billed: None,
            streamed: None,
            first_ms: None,
            live: false,
            billed_usd: None,
            price_from: None,
            at,
            source: "playground".to_owned(),
            side: "tts".to_owned(),
            model: "groq/canopylabs/orpheus-v1-english".to_owned(),
            route: None,
            service: None,
            answered_model: None,
            outcome: "provider_error".to_owned(),
            status: 502,
            latency_ms: 300,
            audio_seconds: None,
            characters: Some(42),
            language: None,
            cost_usd: None,
            price_as_of: None,
            app_key: None,
            app: None,
            cost_basis: None,
            inr_per_usd: None,
        },
        attempts: vec![Attempt {
            target: "groq/canopylabs/orpheus-v1-english".to_owned(),
            outcome: "provider_error".to_owned(),
            latency_ms: 300,
            provider_status: Some(500),
        }],
    }
}

fn all(from: u64, to: u64) -> Filter {
    Filter {
        from,
        to,
        ..Filter::default()
    }
}

#[test]
fn a_kept_request_reads_back_with_its_attempts_in_order() {
    let (_folder, store) = fresh();
    let entry = answered(1_000);
    store.record(std::slice::from_ref(&entry)).unwrap();

    let page = store.activity(&all(0, 2_000), None, 10).unwrap();
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].request, entry.request);
    assert_eq!(page[0].attempts, 2);

    let (found, attempts) = store.request(page[0].id).unwrap().unwrap();
    assert_eq!(found, page[0]);
    assert_eq!(attempts, entry.attempts);
    assert_eq!(store.request(page[0].id + 1).unwrap(), None);
}

#[test]
fn activity_pages_newest_first_by_the_number_of_the_last_row() {
    let (_folder, store) = fresh();
    let entries: Vec<Entry> = (0..5).map(|n| answered(1_000 + n)).collect();
    store.record(&entries).unwrap();

    let first = store.activity(&all(0, 2_000), None, 2).unwrap();
    let times: Vec<u64> = first.iter().map(|row| row.request.at).collect();
    assert_eq!(times, [1_004, 1_003]);

    let second = store
        .activity(&all(0, 2_000), Some(first[1].id), 2)
        .unwrap();
    let times: Vec<u64> = second.iter().map(|row| row.request.at).collect();
    assert_eq!(times, [1_002, 1_001]);

    let last = store
        .activity(&all(0, 2_000), Some(second[1].id), 2)
        .unwrap();
    assert_eq!(last.len(), 1);
    assert!(
        store
            .activity(&all(0, 2_000), Some(last[0].id), 2)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_page_holds_at_most_the_largest_page_and_at_least_one_row() {
    let (_folder, store) = fresh();
    let entries: Vec<Entry> = (0..u64::from(MAX_PAGE) + 5).map(answered).collect();
    store.record(&entries).unwrap();

    let huge = store.activity(&all(0, 10_000), None, 10_000).unwrap();
    assert_eq!(huge.len(), MAX_PAGE as usize);
    assert_eq!(store.activity(&all(0, 10_000), None, 0).unwrap().len(), 1);
}

#[test]
fn the_filters_narrow_by_time_side_outcome_source_and_service() {
    let (_folder, store) = fresh();
    store
        .record(&[answered(1_000), failed(1_100), answered(5_000)])
        .unwrap();
    let count = |filter: Filter| store.activity(&filter, None, 50).unwrap().len();

    assert_eq!(count(all(0, 2_000)), 2);
    assert_eq!(count(all(1_000, 1_100)), 1, "the end is not included");
    assert_eq!(
        count(Filter {
            side: Some("tts".to_owned()),
            ..all(0, 9_000)
        }),
        1
    );
    assert_eq!(
        count(Filter {
            answered: Some(false),
            ..all(0, 9_000)
        }),
        1
    );
    assert_eq!(
        count(Filter {
            answered: Some(true),
            ..all(0, 9_000)
        }),
        2
    );
    assert_eq!(
        count(Filter {
            source: Some("playground".to_owned()),
            ..all(0, 9_000)
        }),
        1
    );
    // A service counts when it answered or was only tried.
    assert_eq!(
        count(Filter {
            service: Some("busy".to_owned()),
            ..all(0, 9_000)
        }),
        2
    );
    assert_eq!(
        count(Filter {
            service: Some("groq".to_owned()),
            ..all(0, 9_000)
        }),
        3
    );
    // A wildcard of LIKE in a name matches only itself.
    assert_eq!(
        count(Filter {
            service: Some("%".to_owned()),
            ..all(0, 9_000)
        }),
        0
    );
}

#[test]
fn old_requests_go_with_their_attempts() {
    let (_folder, store) = fresh();
    store.record(&[answered(1_000), answered(3_000)]).unwrap();
    let old = store.activity(&all(0, 2_000), None, 1).unwrap()[0].id;

    assert_eq!(store.prune_usage(2_000).unwrap(), 1);

    assert_eq!(store.request(old).unwrap(), None);
    assert_eq!(store.activity(&all(0, 9_000), None, 10).unwrap().len(), 1);
    assert_eq!(store.prune_usage(2_000).unwrap(), 0);
}

#[test]
fn usage_sums_by_service_model_and_day() {
    let (_folder, store) = fresh();
    let day = 86_400;
    store
        .record(&[answered(day + 10), answered(day + 20), failed(2 * day + 5)])
        .unwrap();

    let usage = store.usage(0, 10 * day, 0).unwrap();

    assert_eq!(usage.total.requests, 3);
    assert_eq!(usage.total.failures, 1);
    assert!((usage.total.audio_seconds - 180.0).abs() < 1e-9);
    assert_eq!(usage.total.characters, 42);
    assert_eq!(usage.total.mean_latency_ms, 660);
    assert!((usage.total.cost_usd - 0.002).abs() < 1e-12);
    assert_eq!(usage.total.unpriced, 0, "the failed request had no answer");
    assert_eq!(usage.prices_as_of.as_deref(), Some("2026-12-11"));

    let services: Vec<(Option<&str>, u64)> = usage
        .by_service
        .iter()
        .map(|group| (group.service.as_deref(), group.sums.requests))
        .collect();
    assert_eq!(services, [(Some("groq"), 2), (None, 1)]);

    assert_eq!(usage.by_model.len(), 1);
    assert_eq!(
        usage.by_model[0].model.as_deref(),
        Some("whisper-large-v3-turbo")
    );
    assert_eq!(usage.by_model[0].side.as_deref(), Some("stt"));

    let days: Vec<(u64, u64)> = usage
        .by_day
        .iter()
        .map(|day| (day.start, day.sums.requests))
        .collect();
    assert_eq!(days, [(day, 2), (2 * day, 1)]);
}

#[test]
fn days_follow_the_readers_clock() {
    let (_folder, store) = fresh();
    let day = 86_400;
    // 20:00 UTC is 01:30 the next day at UTC+05:30.
    store.record(&[answered(day + 20 * 3_600)]).unwrap();
    let offset = 5 * 3_600 + 1_800;

    let usage = store.usage(0, 10 * day, offset).unwrap();

    assert_eq!(usage.by_day.len(), 1);
    assert_eq!(usage.by_day[0].start, 2 * day - 19_800);
}

#[test]
fn a_request_that_answered_without_a_price_is_counted_as_unpriced() {
    let (_folder, store) = fresh();
    let mut entry = answered(1_000);
    entry.request.cost_usd = None;
    entry.request.price_as_of = None;
    store.record(&[entry]).unwrap();

    let usage = store.usage(0, 2_000, 0).unwrap();

    assert_eq!(usage.total.unpriced, 1);
    assert!(usage.total.cost_usd.abs() < f64::EPSILON);
    assert_eq!(usage.prices_as_of, None);
}

#[test]
fn an_empty_range_sums_to_nothing() {
    let (_folder, store) = fresh();

    let usage = store.usage(0, 1_000, 0).unwrap();

    assert_eq!(usage.total.requests, 0);
    assert_eq!(usage.total.mean_latency_ms, 0);
    assert!(usage.by_service.is_empty());
    assert!(usage.by_day.is_empty());
}

#[test]
fn an_export_is_the_range_earliest_first() {
    let (_folder, store) = fresh();
    store
        .record(&[answered(1_000), failed(1_500), answered(9_000)])
        .unwrap();

    let rows = store.requests_between(0, 2_000).unwrap();

    let times: Vec<u64> = rows.iter().map(|row| row.request.at).collect();
    assert_eq!(times, [1_000, 1_500]);
}

#[test]
fn a_store_from_before_the_usage_log_gains_it() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("speakmux.db");
    {
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE admin (id INTEGER PRIMARY KEY CHECK (id = 1), \
                 password_hash TEXT NOT NULL, changed_at INTEGER NOT NULL) STRICT; \
                 CREATE TABLE sessions (id_hash BLOB PRIMARY KEY CHECK (length(id_hash) = 32), \
                 created_at INTEGER NOT NULL, last_seen_at INTEGER NOT NULL) STRICT; \
                 CREATE INDEX sessions_by_last_seen ON sessions (last_seen_at); \
                 INSERT INTO admin VALUES (1, 'hash', 5); \
                 PRAGMA user_version = 1;",
            )
            .unwrap();
    }

    let store = Store::open(&path).unwrap();

    assert_eq!(store.password().unwrap().as_deref(), Some("hash"));
    store.record(&[answered(1_000)]).unwrap();
    assert_eq!(store.activity(&all(0, 2_000), None, 5).unwrap().len(), 1);
}

/// [`answered`] at `at` with `count` calls whose bill is read from the
/// provider, each first due at `at + 120`.
fn with_calls(at: u64, count: usize) -> Entry {
    let mut entry = answered(at);
    entry.calls = (0..count)
        .map(|place| speakmux_store::usage::Call {
            call: format!("call-{place}"),
            side: "tts".to_owned(),
            entry: "deepgram".to_owned(),
            credential: 1,
            reference: "env:DEEPGRAM_KEY".to_owned(),
            first_look_at: at + 120,
        })
        .collect();
    entry
}

#[test]
fn a_request_with_calls_waits_and_each_call_is_due_from_its_first_look() {
    use speakmux_store::usage::WAITING;
    let (_folder, store) = fresh();
    store
        .record(&[with_calls(1_000, 2), answered(1_001)])
        .unwrap();

    assert!(store.due_calls(1_119, 50).unwrap().is_empty());
    let due = store.due_calls(1_120, 50).unwrap();

    assert_eq!(due.len(), 2);
    assert_eq!(due[0].call.call, "call-0");
    assert_eq!(due[1].position, 1);
    assert_eq!(due[0].at, 1_000);
    assert_eq!(due[0].looks, 0);
    assert_eq!(due[0].call.credential, 1);
    assert_eq!(due[0].call.reference, "env:DEEPGRAM_KEY");
    let rows = store.requests_between(0, 2_000).unwrap();
    assert_eq!(rows[0].request.billed.as_deref(), Some(WAITING));
    assert_eq!(rows[1].request.billed, None, "a request without calls");
    assert_eq!(store.due_calls(1_120, 1).unwrap().len(), 1, "the limit");
}

#[test]
fn the_bill_of_a_request_is_the_sum_of_its_calls_once_every_call_is_billed() {
    use speakmux_store::usage::{BILLED, Looked, WAITING};
    let (_folder, store) = fresh();
    store.record(&[with_calls(1_000, 2)]).unwrap();
    let id = store.requests_between(0, 2_000).unwrap()[0].id;

    store.call_looked(id, 0, Looked::Billed(0.25)).unwrap();
    let half = store.request(id).unwrap().unwrap().0.request;
    assert_eq!(half.billed.as_deref(), Some(WAITING));
    assert_eq!(half.billed_usd, None);
    store.call_looked(id, 1, Looked::Again(5_000)).unwrap();
    assert!(store.due_calls(4_999, 50).unwrap().is_empty());
    assert_eq!(store.due_calls(5_000, 50).unwrap()[0].looks, 1);
    store.call_looked(id, 1, Looked::Billed(0.5)).unwrap();

    let whole = store.request(id).unwrap().unwrap().0.request;
    assert_eq!(whole.billed.as_deref(), Some(BILLED));
    assert_eq!(whole.billed_usd, Some(0.75));
    assert!(store.due_calls(10_000, 50).unwrap().is_empty());
    let usage = store.usage(0, 2_000, 0).unwrap();
    assert_eq!(usage.total.billed, 1);
    assert!((usage.total.billed_usd - 0.75).abs() < 1e-12);
    assert!((usage.total.spent_usd - 0.75).abs() < 1e-12);
    assert!((usage.total.cost_usd - 0.001).abs() < 1e-12);
}

#[test]
fn one_call_whose_bill_is_unknown_leaves_the_estimate() {
    use speakmux_store::usage::{Looked, UNKNOWN};
    let (_folder, store) = fresh();
    store.record(&[with_calls(1_000, 2)]).unwrap();
    let id = store.requests_between(0, 2_000).unwrap()[0].id;

    store.call_looked(id, 0, Looked::Billed(0.25)).unwrap();
    store.call_looked(id, 1, Looked::Unknown).unwrap();

    let request = store.request(id).unwrap().unwrap().0.request;
    assert_eq!(request.billed.as_deref(), Some(UNKNOWN));
    assert_eq!(request.billed_usd, None);
    let total = store.usage(0, 2_000, 0).unwrap().total;
    assert!((total.spent_usd - 0.001).abs() < 1e-12);
}

#[test]
fn a_request_without_estimate_but_with_a_bill_is_not_unpriced() {
    use speakmux_store::usage::Looked;
    let (_folder, store) = fresh();
    let mut entry = with_calls(1_000, 1);
    entry.request.cost_usd = None;
    store.record(&[entry]).unwrap();
    let id = store.requests_between(0, 2_000).unwrap()[0].id;
    assert_eq!(store.usage(0, 2_000, 0).unwrap().total.unpriced, 1);

    store.call_looked(id, 0, Looked::Billed(0.01)).unwrap();

    assert_eq!(store.usage(0, 2_000, 0).unwrap().total.unpriced, 0);
}

#[test]
fn removing_old_requests_removes_their_calls() {
    let (_folder, store) = fresh();
    store.record(&[with_calls(1_000, 2)]).unwrap();

    store.prune_usage(2_000).unwrap();

    assert!(store.due_calls(10_000, 50).unwrap().is_empty());
}

/// A streamed answer keeps how it was made and its first sound, which is the
/// time the mean takes; a client that left is no failure, a break is one.
#[test]
fn streamed_answers_are_kept_and_counted_by_their_first_sound() {
    let (_folder, store) = fresh();
    let streamed = |at: u64, outcome: &str| {
        let mut entry = answered(at);
        entry.request.outcome = outcome.to_owned();
        entry.request.latency_ms = 9_000;
        entry.request.streamed = Some("pieces".to_owned());
        entry.request.first_ms = Some(300);
        entry
    };
    let mut whole = answered(4);
    whole.request.latency_ms = 900;
    let entries = [
        streamed(1, OK),
        streamed(2, CLIENT_CLOSED),
        streamed(3, STREAM_BROKEN),
        whole,
    ];
    store.record(&entries).unwrap();

    let total = store.usage(0, 10, 0).unwrap().total;
    assert_eq!((total.requests, total.failures), (4, 1));
    assert_eq!(total.mean_latency_ms, (3 * 300 + 900) / 4);
    let of = |answered: bool| {
        let filter = Filter {
            from: 0,
            to: 10,
            answered: Some(answered),
            ..Filter::default()
        };
        let rows = store.activity(&filter, None, 10).unwrap();
        rows.into_iter()
            .map(|row| row.request.at)
            .collect::<Vec<_>>()
    };
    assert_eq!(of(true), [4, 2, 1]);
    assert_eq!(of(false), [3]);
    let kept = store.requests_between(0, 2).unwrap();
    assert_eq!(kept[0].request, entries[0].request);
}

/// A live transcription keeps the time to its first words; how long it was
/// open is no time of an answer, so the mean leaves it out.
#[test]
fn a_live_transcription_is_kept_and_not_in_the_mean() {
    let (_folder, store) = fresh();
    let mut live = answered(1);
    live.request.live = true;
    live.request.status = 101;
    live.request.latency_ms = 240_000;
    live.request.first_ms = Some(450);
    let mut whole = answered(2);
    whole.request.latency_ms = 900;
    store.record(&[live.clone(), whole]).unwrap();

    let total = store.usage(0, 10, 0).unwrap().total;
    assert_eq!((total.requests, total.failures), (2, 0));
    assert_eq!(total.mean_latency_ms, 900);
    assert_eq!(
        store.requests_between(0, 2).unwrap()[0].request,
        live.request
    );
}
