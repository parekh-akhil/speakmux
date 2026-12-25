//! End-to-end checks of `provider passthrough` and `key passthrough`: what
//! apps reach of a provider's own API, and which app may.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod home_common;

use home_common::{GOOD, Home, Provider, Ran};

fn done(ran: Ran) -> String {
    assert_eq!(ran.code, Some(0), "{ran:?}");
    ran.stdout
}

/// The same while a gateway runs and while none does.
fn it_is_switched(home: &Home) {
    let config = || std::fs::read_to_string(home.path("config.toml")).unwrap();
    let run = |args: &[&str]| done(home.run(args));
    assert!(!run(&["provider", "list"]).contains("Pass-through"));

    let told = run(&["provider", "passthrough", "local", "speech"]);
    assert!(told.contains("/passthrough/local/"), "{told}");
    assert!(told.contains("speakmux key passthrough NAME on"), "{told}");
    assert!(config().contains("passthrough = \"speech\"\n"));
    assert!(run(&["provider", "list"]).contains("Pass-through    speech"));
    let told = run(&["provider", "passthrough", "local", "all"]);
    assert!(told.contains("change or delete"), "{told}");
    assert!(config().contains("passthrough = \"all\"\n"));
    run(&["provider", "passthrough", "local", "off"]);
    assert!(!config().contains("passthrough"));

    assert!(!run(&["key", "list"]).contains("may use pass-through"));
    run(&["key", "passthrough", "Radio", "on"]);
    assert!(run(&["key", "list"]).contains(", may use pass-through"));
    run(&["key", "passthrough", "radio", "off"]);
    assert!(!run(&["key", "list"]).contains("may use pass-through"));
}

#[test]
fn a_provider_and_a_key_are_switched_with_and_without_a_gateway() {
    let home = Home::new();
    let provider = Provider::new();
    done(provider.add(&home, GOOD, &["--stt-model", "zq-stt"]));
    done(home.run(&["key", "create", "Radio"]));

    it_is_switched(&home);
    let _gateway = home.serve();
    it_is_switched(&home);

    for (args, said) in [
        (["provider", "passthrough", "zq", "all"], "zq"),
        (["key", "passthrough", "zq", "on"], "speakmux key list"),
    ] {
        let ran = home.run(&args);
        assert_eq!(ran.code, Some(1), "{ran:?}");
        assert!(ran.stderr.contains(said), "{ran:?}");
    }
    let ran = home.run(&["provider", "passthrough", "local", "some"]);
    assert_eq!(ran.code, Some(2), "{ran:?}");
}
