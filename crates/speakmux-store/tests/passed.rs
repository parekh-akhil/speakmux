//! The calls to a provider's own API in the usage log.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_store::passed::{PassedCall, PassedSums};
use speakmux_store::{NewAccessKey, Store};

fn call(at: u64, app_key: Option<i64>, app: Option<&str>) -> PassedCall {
    PassedCall {
        at,
        service: "deepgram".to_owned(),
        method: "POST".to_owned(),
        endpoint: "/v1/listen".to_owned(),
        status: 200,
        outcome: "ok".to_owned(),
        latency_ms: 840,
        bytes_in: 64_000,
        bytes_out: 512,
        app_key,
        app: app.map(str::to_owned),
    }
}

#[test]
fn calls_are_kept_apart_from_requests_and_read_newest_first() {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(&folder.path().join("speakmux.db")).unwrap();
    let calls = [call(100, None, Some("GATEWAY_KEY")), call(200, None, None)];
    store.record_passed(&calls).unwrap();
    store.record_passed(&[]).unwrap();

    let [first, second] = calls;
    let read = |from, to, limit| store.passed_calls(from, to, limit).unwrap();
    assert_eq!(read(0, 1_000, 10), [second.clone(), first.clone()]);
    assert_eq!(read(0, 1_000, 1), std::slice::from_ref(&second));
    assert_eq!(read(100, 200, 10), [first]);

    // Kept as long as a request, and counted as none.
    assert_eq!(store.prune_usage(150).unwrap(), 0);
    assert_eq!(read(0, 1_000, 10), [second]);
}

#[test]
fn the_sums_are_by_service_and_app() {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(&folder.path().join("speakmux.db")).unwrap();
    assert_eq!(store.passed_sums(0, 1_000).unwrap(), []);
    let of = |outcome: &str, app: Option<&str>| PassedCall {
        outcome: outcome.to_owned(),
        ..call(100, None, app)
    };
    let calls = [
        of("ok", Some("A")),
        of("status_401", Some("A")),
        of("client_closed", Some("A")),
        of("stream_broken", None),
        call(2_000, None, None),
    ];
    store.record_passed(&calls).unwrap();

    let sums = |app: Option<&str>, calls: u64, failures: u64| PassedSums {
        service: "deepgram".to_owned(),
        app: app.map(str::to_owned),
        calls,
        failures,
        bytes_in: calls * 64_000,
        bytes_out: calls * 512,
    };
    assert_eq!(
        store.passed_sums(0, 1_000).unwrap(),
        [sums(Some("A"), 3, 1), sums(None, 1, 1)]
    );
}

#[test]
fn a_call_has_the_name_its_key_has_now_or_had() {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(&folder.path().join("speakmux.db")).unwrap();
    let made = store.create_access_key(NewAccessKey {
        name: "Radio",
        hash: &[1; 32],
        last_four: "wxyz",
        now: 100,
    });
    assert!(matches!(made, Ok(speakmux_store::KeyChange::Done(_))));
    let id = store.access_keys().unwrap()[0].id;
    store.record_passed(&[call(100, Some(id), None)]).unwrap();
    let app = || store.passed_calls(0, 1_000, 1).unwrap()[0].app.clone();

    assert_eq!(app().as_deref(), Some("Radio"));
    store.rename_access_key(id, "Kitchen").unwrap();
    assert_eq!(app().as_deref(), Some("Kitchen"));
    store.delete_access_key(id).unwrap();
    assert_eq!(app().as_deref(), Some("Kitchen"));
}
