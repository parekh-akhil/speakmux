//! The voices made from a recording: kept by name, and gone from the disk
//! once deleted.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use speakmux_store::{MAX_CLONED_VOICES, NewClonedVoice, Store, VoiceChange};

fn new<'a>(service: &'a str, name: &'a str, print: &'a str) -> NewClonedVoice<'a> {
    NewClonedVoice {
        service,
        name,
        print,
        now: 1_000,
    }
}

/// Whether a file of the store in `folder` holds `text`.
fn on_disk(folder: &Path, text: &str) -> bool {
    std::fs::read_dir(folder).unwrap().any(|file| {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        bytes
            .windows(text.len())
            .any(|part| part == text.as_bytes())
    })
}

#[test]
fn a_voice_is_kept_by_entry_and_name_and_deleted_from_the_disk() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("speakmux.db");
    let store = Store::open(&path).unwrap();
    let print = "zq-print-".repeat(300);
    let VoiceChange::Done(made) = store
        .keep_cloned_voice(new("gnani", "Asha", &print))
        .unwrap()
    else {
        panic!("not kept");
    };
    assert_eq!((made.name.as_str(), made.created_at), ("Asha", 1_000));
    assert!(!format!("{made:?}").contains("zq-print"));

    let again = store.keep_cloned_voice(new("gnani", "ASHA", "other"));
    assert_eq!(again.unwrap(), VoiceChange::NameTaken);
    let full = store.no_room_for_voice("gnani", "asha").unwrap();
    assert_eq!(full, Some(VoiceChange::NameTaken));
    assert_eq!(store.no_room_for_voice("other", "Asha").unwrap(), None);
    drop(store);

    let store = Store::open(&path).unwrap();
    assert_eq!(store.cloned_voices().unwrap(), std::slice::from_ref(&made));
    assert!(on_disk(folder.path(), "zq-print"));
    assert!(store.delete_cloned_voice(made.id).unwrap());
    assert!(!store.delete_cloned_voice(made.id).unwrap());
    assert_eq!(store.cloned_voices().unwrap(), []);
    assert!(!on_disk(folder.path(), "zq-print"));
}

#[test]
fn the_store_keeps_so_many_and_no_more() {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(&folder.path().join("speakmux.db")).unwrap();
    for number in 0..MAX_CLONED_VOICES {
        let made = store.keep_cloned_voice(new("gnani", &number.to_string(), "print"));
        assert!(matches!(made.unwrap(), VoiceChange::Done(_)));
    }
    let more = store.keep_cloned_voice(new("gnani", "one more", "print"));
    assert_eq!(more.unwrap(), VoiceChange::TooMany);
}
