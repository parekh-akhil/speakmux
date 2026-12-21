//! The store: the file, its tables, the admin password and the sessions.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use speakmux_store::{
    KeyModels, KeyNote, ModelNote, SESSION_HASH_BYTES, Session, SessionLimits, Store, StoreError,
    Test,
};

const LIMITS: SessionLimits = SessionLimits {
    idle: 100,
    absolute: 1_000,
};

fn hash(byte: u8) -> [u8; SESSION_HASH_BYTES] {
    [byte; SESSION_HASH_BYTES]
}

/// A store in a folder of its own, which lives as long as the folder.
fn fresh() -> (tempfile::TempDir, Store) {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(&folder.path().join("speakmux.db")).unwrap();
    (folder, store)
}

#[test]
fn a_new_file_has_no_password_and_no_session() {
    let (_folder, store) = fresh();

    assert_eq!(store.password().unwrap(), None);
    assert_eq!(store.session_count().unwrap(), 0);
    assert!(store.path().ends_with("speakmux.db"));
}

#[cfg(unix)]
#[test]
fn a_new_file_is_for_its_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let (folder, _store) = fresh();

    let mode = std::fs::metadata(folder.path().join("speakmux.db"))
        .unwrap()
        .permissions()
        .mode();

    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn what_is_stored_is_there_when_the_file_is_opened_again() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("speakmux.db");
    {
        let store = Store::open(&path).unwrap();
        store.set_password("$argon2id$first", 10).unwrap();
        store.create_session(&hash(1), 10).unwrap();
    }

    let store = Store::open(&path).unwrap();

    assert_eq!(
        store.password().unwrap().as_deref(),
        Some("$argon2id$first")
    );
    assert_eq!(store.session_count().unwrap(), 1);
}

#[test]
fn a_new_password_replaces_the_old_one_and_ends_every_session() {
    let (_folder, store) = fresh();
    store.set_password("$argon2id$first", 10).unwrap();
    store.create_session(&hash(1), 10).unwrap();
    store.create_session(&hash(2), 10).unwrap();

    store.set_password("$argon2id$second", 20).unwrap();

    assert_eq!(
        store.password().unwrap().as_deref(),
        Some("$argon2id$second")
    );
    assert_eq!(store.session_count().unwrap(), 0);
    assert_eq!(store.session(&hash(1), 21, LIMITS).unwrap(), None);
}

#[test]
fn a_session_is_found_by_its_hash_and_marked_as_used() {
    let (_folder, store) = fresh();
    store.create_session(&hash(1), 10).unwrap();

    assert_eq!(
        store.session(&hash(1), 50, LIMITS).unwrap(),
        Some(Session {
            created_at: 10,
            last_seen_at: 10
        })
    );
    assert_eq!(
        store.session(&hash(1), 149, LIMITS).unwrap(),
        Some(Session {
            created_at: 10,
            last_seen_at: 50
        })
    );
    assert_eq!(store.session(&hash(2), 149, LIMITS).unwrap(), None);
}

#[test]
fn a_session_unused_for_the_idle_limit_ends() {
    let (_folder, store) = fresh();
    store.create_session(&hash(1), 10).unwrap();

    assert_eq!(store.session(&hash(1), 110, LIMITS).unwrap(), None);
    assert_eq!(
        store.session_count().unwrap(),
        0,
        "the ended session is deleted"
    );
}

#[test]
fn a_session_ends_at_the_absolute_limit_however_much_it_is_used() {
    let (_folder, store) = fresh();
    store.create_session(&hash(1), 0).unwrap();
    for now in (50..1_000).step_by(50) {
        assert!(
            store.session(&hash(1), now, LIMITS).unwrap().is_some(),
            "{now}"
        );
    }

    assert_eq!(store.session(&hash(1), 1_000, LIMITS).unwrap(), None);
}

#[test]
fn a_session_ends_when_it_is_deleted() {
    let (_folder, store) = fresh();
    store.create_session(&hash(1), 10).unwrap();
    store.create_session(&hash(2), 10).unwrap();

    store.delete_session(&hash(1)).unwrap();
    store.delete_session(&hash(9)).unwrap();

    assert_eq!(store.session(&hash(1), 11, LIMITS).unwrap(), None);
    assert!(store.session(&hash(2), 11, LIMITS).unwrap().is_some());
}

#[test]
fn pruning_deletes_the_sessions_past_a_limit_only() {
    let (_folder, store) = fresh();
    store.create_session(&hash(1), 0).unwrap();
    store.create_session(&hash(2), 50).unwrap();
    store.create_session(&hash(3), 120).unwrap();

    assert_eq!(store.prune_sessions(150, LIMITS).unwrap(), 2);
    assert_eq!(store.session_count().unwrap(), 1);
    assert!(store.session(&hash(3), 150, LIMITS).unwrap().is_some());
}

#[test]
fn the_same_hash_cannot_start_two_sessions() {
    let (_folder, store) = fresh();
    store.create_session(&hash(1), 10).unwrap();

    assert!(matches!(
        store.create_session(&hash(1), 11),
        Err(StoreError::Sqlite(_))
    ));
}

#[test]
fn a_file_written_by_a_newer_speakmux_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("speakmux.db");
    drop(Store::open(&path).unwrap());
    let connection = rusqlite_set_version(&path, 99);
    drop(connection);

    let error = Store::open(&path).unwrap_err();

    assert!(
        matches!(error, StoreError::TooNew { found: 99, .. }),
        "{error}"
    );
    assert!(error.to_string().contains("newer speakmux"), "{error}");
}

#[test]
fn a_file_that_is_not_a_database_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("speakmux.db");
    std::fs::write(
        &path,
        "this is not a database, and it is long enough to be read",
    )
    .unwrap();

    let error = Store::open(&path).unwrap_err();

    assert!(matches!(error, StoreError::Open { .. }), "{error}");
    assert!(error.to_string().contains("could not be opened"), "{error}");
}

#[test]
fn a_file_in_a_folder_that_does_not_exist_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let path: PathBuf = folder.path().join("missing").join("speakmux.db");

    let error = Store::open(&path).unwrap_err();

    assert!(matches!(error, StoreError::Open { .. }), "{error}");
    assert!(error.to_string().contains("missing"), "{error}");
}

/// Sets the version of the tables of the file at `path` as a newer
/// speakmux would.
fn rusqlite_set_version(path: &std::path::Path, version: i64) -> rusqlite::Connection {
    let connection = rusqlite::Connection::open(path).unwrap();
    connection
        .pragma_update(None, "user_version", version)
        .unwrap();
    connection
}

#[test]
fn a_key_is_noted_with_its_service_and_its_last_test_never_its_value() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("speakmux.db")).unwrap();
    assert_eq!(store.keys().unwrap(), []);
    store.key_added("secret:GROQ_2", "groq", 100).unwrap();
    store
        .key_tested(
            "secret:GROQ_2",
            Test::Rejected,
            Some("Invalid API key"),
            120,
        )
        .unwrap();
    store
        .key_tested("env:GROQ_KEY", Test::Works, None, 130)
        .unwrap();
    store.key_added("secret:GROQ_2", "groq", 140).unwrap();
    let notes = store.keys().unwrap();
    assert_eq!(
        notes,
        [
            KeyNote {
                reads_billing: None,
                reference: "env:GROQ_KEY".into(),
                service: None,
                added_at: None,
                tested: Some((130, Test::Works, None)),
                models: None,
            },
            KeyNote {
                reads_billing: None,
                reference: "secret:GROQ_2".into(),
                service: Some("groq".into()),
                added_at: Some(140),
                tested: Some((120, Test::Rejected, Some("Invalid API key".into()))),
                models: None,
            },
        ]
    );
    assert_eq!(store.key("env:GROQ_KEY").unwrap(), Some(notes[0].clone()));
    store.forget_key("env:GROQ_KEY").unwrap();
    assert_eq!(store.key("env:GROQ_KEY").unwrap(), None);
    assert_eq!(Test::NotOffered.name(), "not_offered");
}

#[test]
fn a_test_keeps_the_models_it_listed_in_place_of_the_last_list() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("speakmux.db")).unwrap();
    store
        .key_tested("env:DEEPGRAM_KEY", Test::Works, None, 100)
        .unwrap();
    let nova = ModelNote {
        id: "nova-3".into(),
        side: Some("stt".into()),
        voices: Vec::new(),
    };
    let aura = ModelNote {
        id: "aura-2".into(),
        side: Some("tts".into()),
        voices: vec!["aura-2-asteria-en".into(), "aura-2-thalia-en".into()],
    };
    let other = ModelNote {
        id: "whisper-small".into(),
        side: None,
        voices: Vec::new(),
    };
    store
        .key_models(
            "env:DEEPGRAM_KEY",
            Some((100, &[nova.clone(), aura.clone()])),
        )
        .unwrap();
    let found = store.key("env:DEEPGRAM_KEY").unwrap().unwrap();
    assert_eq!(
        found.models,
        Some(KeyModels {
            read_at: 100,
            models: vec![aura, nova],
        })
    );
    store
        .key_models(
            "env:DEEPGRAM_KEY",
            Some((200, std::slice::from_ref(&other))),
        )
        .unwrap();
    let found = &store.keys().unwrap()[0];
    assert_eq!(
        found.models,
        Some(KeyModels {
            read_at: 200,
            models: vec![other],
        })
    );
    store.key_models("env:DEEPGRAM_KEY", None).unwrap();
    assert_eq!(store.key("env:DEEPGRAM_KEY").unwrap().unwrap().models, None);
    store
        .key_models("env:DEEPGRAM_KEY", Some((300, &[])))
        .unwrap();
    assert_eq!(
        store.key("env:DEEPGRAM_KEY").unwrap().unwrap().models,
        Some(KeyModels {
            read_at: 300,
            models: Vec::new(),
        })
    );
    store.forget_key("env:DEEPGRAM_KEY").unwrap();
    assert_eq!(store.key("env:DEEPGRAM_KEY").unwrap(), None);
}

#[test]
fn the_models_of_a_key_the_store_does_not_know_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("speakmux.db")).unwrap();
    let model = ModelNote {
        id: "nova-3".into(),
        side: Some("stt".into()),
        voices: Vec::new(),
    };
    assert!(
        store
            .key_models("env:NOBODY", Some((1, std::slice::from_ref(&model))))
            .is_err()
    );
}

#[test]
fn a_key_notes_whether_it_may_read_what_was_billed() {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(&folder.path().join("speakmux.db")).unwrap();
    assert_eq!(store.key("env:K").unwrap(), None);

    store.key_reads_billing("env:K", false).unwrap();
    assert_eq!(
        store.key("env:K").unwrap().unwrap().reads_billing,
        Some(false)
    );
    store.key_reads_billing("env:K", true).unwrap();

    let notes = store.keys().unwrap();
    assert_eq!(notes[0].reads_billing, Some(true));
}
