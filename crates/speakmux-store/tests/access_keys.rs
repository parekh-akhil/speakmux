//! The access keys of apps: kept by hash, named once, switched, deleted,
//! and the app of each logged request.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_store::usage::{Entry, Filter, OK, Request};
use speakmux_store::{
    ACCESS_KEY_HASH_BYTES, AccessKey, KeyChange, KeyHash, MAX_ACCESS_KEYS, NewAccessKey, Store,
};

fn fresh() -> (tempfile::TempDir, Store) {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(&folder.path().join("speakmux.db")).unwrap();
    (folder, store)
}

fn hash(byte: u8) -> [u8; ACCESS_KEY_HASH_BYTES] {
    [byte; ACCESS_KEY_HASH_BYTES]
}

fn make(store: &Store, name: &str, byte: u8, now: u64) -> KeyChange {
    store
        .create_access_key(NewAccessKey {
            name,
            hash: &hash(byte),
            last_four: "wxyz",
            now,
        })
        .unwrap()
}

/// What a request is checked against for `key`, made from `byte`.
fn held(key: &AccessKey, byte: u8) -> KeyHash {
    KeyHash {
        id: key.id,
        hash: hash(byte),
        pass_through: key.pass_through,
    }
}

fn made(store: &Store, name: &str, byte: u8) -> AccessKey {
    match make(store, name, byte, 100) {
        KeyChange::Done(key) => key,
        other => panic!("{other:?}"),
    }
}

/// A request of the app whose key is `app_key`, named `app`, at `at`.
fn request(at: u64, app_key: Option<i64>, app: Option<&str>) -> Entry {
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
            side: "tts".to_owned(),
            model: "speak".to_owned(),
            route: None,
            service: Some("groq".to_owned()),
            answered_model: Some("orpheus".to_owned()),
            outcome: OK.to_owned(),
            status: 200,
            latency_ms: 10,
            audio_seconds: None,
            characters: Some(5),
            language: None,
            cost_usd: None,
            price_as_of: None,
            app_key,
            app: app.map(str::to_owned),
            cost_basis: None,
            inr_per_usd: None,
        },
        attempts: Vec::new(),
    }
}

#[test]
fn a_new_key_is_on_with_its_name_and_last_four_and_no_use() {
    let (_folder, store) = fresh();

    let key = made(&store, "Kitchen radio", 1);

    assert_eq!(key.name, "Kitchen radio");
    assert_eq!(key.last_four, "wxyz");
    assert_eq!(key.created_at, 100);
    assert_eq!(key.last_used_at, None);
    assert!(key.on);
    assert_eq!(store.access_keys().unwrap(), std::slice::from_ref(&key));
    assert_eq!(store.access_key_hashes().unwrap(), [held(&key, 1)]);
}

#[test]
fn a_name_is_taken_without_regard_to_case() {
    let (_folder, store) = fresh();
    let first = made(&store, "Kitchen radio", 1);

    assert_eq!(make(&store, "KITCHEN RADIO", 2, 100), KeyChange::NameTaken);
    let other = made(&store, "Ärzte app", 3);
    assert_eq!(make(&store, "ärzte APP", 4, 100), KeyChange::NameTaken);
    assert_eq!(
        store.rename_access_key(other.id, "kitchen Radio").unwrap(),
        KeyChange::NameTaken
    );
    // A key may keep its own name in another case.
    match store.rename_access_key(first.id, "kitchen radio").unwrap() {
        KeyChange::Done(key) => assert_eq!(key.name, "kitchen radio"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn no_more_than_the_limit_of_keys_is_kept() {
    let (_folder, store) = fresh();
    for number in 0..MAX_ACCESS_KEYS {
        let byte = u8::try_from(number).unwrap();
        made(&store, &format!("app {number}"), byte);
    }

    assert_eq!(make(&store, "one more", 250, 100), KeyChange::TooMany);
    assert_eq!(store.access_keys().unwrap().len(), 100);
}

#[test]
fn the_same_hash_cannot_be_kept_twice() {
    let (_folder, store) = fresh();
    made(&store, "first", 1);

    assert!(
        store
            .create_access_key(NewAccessKey {
                name: "second",
                hash: &hash(1),
                last_four: "abcd",
                now: 1,
            })
            .is_err()
    );
}

#[test]
fn a_key_turned_off_leaves_the_hashes_and_comes_back_when_turned_on() {
    let (_folder, store) = fresh();
    let key = made(&store, "app", 1);

    let off = store.switch_access_key(key.id, false).unwrap().unwrap();
    assert!(!off.on);
    assert!(store.access_key_hashes().unwrap().is_empty());

    store.switch_access_key(key.id, true).unwrap();
    assert_eq!(store.access_key_hashes().unwrap(), [held(&key, 1)]);
    assert_eq!(store.switch_access_key(99, true).unwrap(), None);
}

#[test]
fn use_is_noted() {
    let (_folder, store) = fresh();
    let key = made(&store, "app", 1);

    store.access_key_used(key.id, 160).unwrap();

    assert_eq!(store.access_keys().unwrap()[0].last_used_at, Some(160));
}

#[test]
fn renaming_or_switching_a_key_that_is_not_there_finds_nothing() {
    let (_folder, store) = fresh();

    assert_eq!(
        store.rename_access_key(7, "anything").unwrap(),
        KeyChange::NotFound
    );
    assert!(!store.delete_access_key(7).unwrap());
}

#[test]
fn a_request_shows_the_name_its_key_has_now_and_keeps_it_after_a_delete() {
    let (_folder, store) = fresh();
    let key = made(&store, "Old name", 1);
    store
        .record(&[
            request(10, Some(key.id), Some("Old name")),
            request(11, None, Some("SPEAKMUX_KEY")),
            request(12, None, None),
        ])
        .unwrap();
    store.rename_access_key(key.id, "New name").unwrap();

    let all = Filter {
        from: 0,
        to: 100,
        ..Filter::default()
    };
    let apps = |store: &Store| -> Vec<Option<String>> {
        store
            .activity(&all, None, 10)
            .unwrap()
            .into_iter()
            .map(|logged| logged.request.app)
            .collect()
    };
    assert_eq!(
        apps(&store),
        [
            None,
            Some("SPEAKMUX_KEY".to_owned()),
            Some("New name".to_owned())
        ]
    );

    assert!(store.delete_access_key(key.id).unwrap());
    // A key made later never takes the number of the deleted one.
    let later = made(&store, "Later", 2);
    assert_ne!(later.id, key.id);
    assert_eq!(
        apps(&store),
        [
            None,
            Some("SPEAKMUX_KEY".to_owned()),
            Some("New name".to_owned())
        ]
    );

    let only = Filter {
        app: Some("New name".to_owned()),
        ..all
    };
    let found = store.activity(&only, None, 10).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].request.at, 10);
}

#[test]
fn usage_sums_requests_by_source_and_app() {
    let (_folder, store) = fresh();
    let key = made(&store, "Kitchen radio", 1);
    let mut playground = request(13, None, None);
    playground.request.source = "playground".to_owned();
    store
        .record(&[
            request(10, Some(key.id), Some("Kitchen radio")),
            request(11, Some(key.id), Some("Kitchen radio")),
            request(12, None, Some("SPEAKMUX_KEY")),
            playground,
        ])
        .unwrap();

    let usage = store.usage(0, 100, 0).unwrap();

    let groups: Vec<(String, Option<String>, u64)> = usage
        .by_app
        .into_iter()
        .map(|group| (group.source, group.app, group.sums.requests))
        .collect();
    assert_eq!(
        groups,
        [
            ("app".to_owned(), Some("Kitchen radio".to_owned()), 2),
            ("app".to_owned(), Some("SPEAKMUX_KEY".to_owned()), 1),
            ("playground".to_owned(), None, 1),
        ]
    );
}

#[test]
fn a_key_may_call_a_providers_own_api_only_when_it_is_let() {
    let (_folder, store) = fresh();
    let key = made(&store, "App", 1);
    assert!(!key.pass_through);

    let on = store.let_access_key_pass(key.id, true).unwrap().unwrap();
    assert!(on.pass_through && on.on);
    assert_eq!(store.access_key_hashes().unwrap(), [held(&on, 1)]);
    // Another change leaves it as it is.
    store.switch_access_key(key.id, false).unwrap();
    let back = store.switch_access_key(key.id, true).unwrap().unwrap();
    assert!(back.pass_through);

    store.let_access_key_pass(key.id, false).unwrap();
    assert!(!store.access_key_hashes().unwrap()[0].pass_through);
    assert_eq!(store.let_access_key_pass(99, true).unwrap(), None);
}
