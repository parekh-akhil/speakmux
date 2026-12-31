//! End-to-end checks of `speakmux voice`, up to the call to a provider: that
//! goes to Gnani itself, so what comes after it is checked in the server's
//! own tests, and by hand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod home_common;

use home_common::{GOOD, Home, Provider, sound};
use speakmux_store::{NewClonedVoice, Store};

#[test]
fn voices_are_listed_and_deleted_while_none_runs() {
    let home = Home::new();
    let added = Provider::new().add(&home, GOOD, &["--tts-model", "zq-tts"]);
    assert_eq!(added.code, Some(0), "{added:?}");
    let none = home.run(&["voice", "list"]);
    assert_eq!(none.code, Some(0), "{none:?}");
    assert!(none.stdout.contains("provider add gnani"), "{none:?}");

    let store = Store::open(&home.path("speakmux.db")).unwrap();
    let kept = store.keep_cloned_voice(NewClonedVoice {
        service: "gnani",
        name: "Asha",
        print: "zq-print",
        now: 1,
    });
    kept.unwrap();
    drop(store);
    let list = home.run(&["voice", "list"]);
    assert!(list.stdout.contains("Asha"), "{list:?}");
    assert!(list.stdout.contains("gnani is gone"), "{list:?}");
    let json = home.run(&["voice", "list", "--json"]);
    assert!(!json.stdout.contains("zq-print"), "{json:?}");

    let unasked = home.run(&["voice", "delete", "Asha"]);
    assert_eq!(unasked.code, Some(1), "{unasked:?}");
    let gone = home.run(&["voice", "delete", "asha", "--yes"]);
    assert_eq!(gone.code, Some(0), "{gone:?}");
    let again = home.run(&["voice", "delete", "Asha", "--yes"]);
    assert_eq!(again.code, Some(1), "{again:?}");
}

#[test]
fn a_voice_is_made_only_of_someone_who_agreed() {
    let home = Home::new();
    let added = Provider::new().add(&home, GOOD, &["--tts-model", "zq-tts"]);
    assert_eq!(added.code, Some(0), "{added:?}");
    let clip = home.path("zq.wav");
    std::fs::write(&clip, sound()).unwrap();
    let clone = ["voice", "clone", "Asha", "--file", clip.to_str().unwrap()];
    let stopped = home.run(&clone);
    assert_eq!(stopped.code, Some(1));
    assert!(stopped.stderr.contains("speakmux start"), "{stopped:?}");

    let _serving = home.serve();
    let unasked = home.run(&clone);
    assert_eq!(unasked.code, Some(1), "{unasked:?}");
    let agreed = home.run(&[&clone[..], &["--speaker-agreed"]].concat());
    assert_eq!(agreed.code, Some(1), "{agreed:?}");
    assert!(agreed.stderr.contains("add Gnani"), "{agreed:?}");
}
