//! End-to-end checks of `provider` and `key`, while a gateway runs and while
//! none does, against a server of the test in place of a provider.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod home_common;

use std::process::Stdio;

use home_common::{GOOD, Home, OTHER, Provider, Ran};

fn json(ran: &Ran) -> serde_json::Value {
    serde_json::from_str(&ran.stdout).unwrap_or_else(|_| panic!("{ran:?}"))
}

fn read(home: &Home, name: &str) -> String {
    std::fs::read_to_string(home.path(name)).unwrap()
}

/// What `provider` does, whether a gateway runs or not.
fn a_provider_comes_and_goes(home: &Home) {
    let provider = Provider::new();

    let rejected = provider.add(home, "zq-wrong", &["--stt-model", "zq-stt"]);
    assert_eq!(rejected.code, Some(1), "{rejected:?}");
    assert!(
        rejected.stderr.contains("nothing was saved"),
        "{rejected:?}"
    );
    assert!(!home.path("secrets.toml").exists());

    let added = provider.add(home, GOOD, &["--stt-model", "zq-stt"]);
    assert_eq!(added.code, Some(0), "{added:?}");
    assert!(added.stdout.contains("local/zq-stt"), "{added:?}");
    assert!(read(home, "secrets.toml").contains(GOOD));
    assert!(!read(home, "config.toml").contains(GOOD));

    let same = provider.add(home, GOOD, &[]);
    assert_eq!(same.code, Some(1), "{same:?}");
    assert!(same.stderr.contains("has this key already"), "{same:?}");
    let second = provider.add(home, OTHER, &[]);
    assert_eq!(second.code, Some(0), "{second:?}");

    let list = json(&home.run(&["provider", "list", "--json"]));
    let keys = list[0]["keys"].as_array().unwrap();
    assert_eq!(keys[0]["key"], "secret:LOCAL_API_KEY");
    assert_eq!(keys[1]["key"], "secret:LOCAL_API_KEY_2");
    assert_eq!(keys[1]["test"]["result"], "works");
    let shown = home.run(&["provider", "list"]);
    assert!(shown.stdout.contains("...1234: works"), "{shown:?}");
    let tested = home.run(&["provider", "test", "local"]);
    assert_eq!(tested.code, Some(0), "{tested:?}");
    assert_eq!(tested.stdout.matches("works, with zq-stt").count(), 2);

    let unsure = home
        .command(&["provider", "remove", "local"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(unsure.status.code(), Some(1));
    let removed = home.run(&["provider", "remove", "local", "--yes"]);
    assert_eq!(removed.code, Some(0), "{removed:?}");
    let none = json(&home.run(&["provider", "list", "--json"]));
    assert_eq!(none, serde_json::json!([]));
}

#[test]
fn a_provider_comes_and_goes_while_a_gateway_runs() {
    let home = Home::new();
    let _serving = home.serve();
    a_provider_comes_and_goes(&home);
    assert_eq!(home.status()["state"], "running");
}

#[test]
fn a_provider_comes_and_goes_while_none_runs() {
    let home = Home::new();
    a_provider_comes_and_goes(&home);
    assert_eq!(home.status()["state"], "stopped");
    assert_eq!(home.status()["ended_unexpectedly"], false);
}

#[test]
fn the_first_provider_makes_the_settings_file() {
    let home = Home::new();
    std::fs::remove_file(home.path("config.toml")).unwrap();
    let missing = home.run(&["provider", "list"]);
    assert_eq!(missing.code, Some(1));
    assert!(missing.stderr.contains("speakmux setup"), "{missing:?}");

    let added = Provider::new().add(&home, GOOD, &["--stt-model", "zq-stt"]);
    assert_eq!(added.code, Some(0), "{added:?}");
    assert!(added.stdout.contains("speakmux start"), "{added:?}");
    let settings = read(&home, "config.toml");
    assert!(settings.starts_with("# The settings of"), "{settings}");
    assert_eq!(home.run(&["check-config"]).code, Some(0));
}

#[test]
fn a_provider_that_a_route_uses_stays() {
    let home = Home::new();
    let added = Provider::new().add(&home, GOOD, &["--stt-model", "zq-stt"]);
    assert_eq!(added.code, Some(0), "{added:?}");
    let route = "\n[chains.zq-route]\nkind = \"stt\"\ndeadline_ms = 1000\n\
                 [[chains.zq-route.steps]]\ntargets = [\"local/zq-stt\"]\n";
    let settings = read(&home, "config.toml") + route;
    std::fs::write(home.path("config.toml"), &settings).unwrap();

    let refused = home.run(&["provider", "remove", "local", "--yes"]);
    assert_eq!(refused.code, Some(1));
    assert!(refused.stderr.contains("zq-route"), "{refused:?}");
    assert_eq!(read(&home, "config.toml"), settings);
}

#[test]
fn a_change_by_hand_is_never_written_over() {
    let home = Home::new();
    let _serving = home.serve();
    let edited = read(&home, "config.toml") + "\n# by hand\n";
    std::fs::write(home.path("config.toml"), &edited).unwrap();

    let refused = Provider::new().add(&home, GOOD, &["--stt-model", "zq-stt"]);

    assert_eq!(refused.code, Some(1));
    assert!(refused.stderr.contains("changed by hand"), "{refused:?}");
    assert_eq!(read(&home, "config.toml"), edited);
}

#[test]
fn keys_of_the_terminal_are_copied_for_the_background() {
    let home = Home::new();
    let settings = "[server]\nlisten = \"127.0.0.1:0\"\n\n[server.auth]\n\
                    keys = [\"env:ZQ_APP\"] # apps\n\n[providers.groq]\nkind = \"groq\"\n\
                    credentials = [\"env:ZQ_GROQ\", \"env:ZQ_APP\"]\n";
    std::fs::write(home.path("config.toml"), settings).unwrap();
    let import = |variables: &[(&str, &str)]| {
        let mut command = home.command(&["provider", "import-keys", "--yes"]);
        command.envs(variables.iter().copied());
        Ran::of(command.output().unwrap())
    };

    let missing = import(&[("ZQ_APP", "zq-app-key")]);
    assert_eq!(missing.code, Some(1));
    assert!(missing.stderr.contains("ZQ_GROQ"), "{missing:?}");
    assert_eq!(read(&home, "config.toml"), settings);

    let copied = import(&[("ZQ_APP", "zq-app-key"), ("ZQ_GROQ", "zq-groq-key")]);
    assert_eq!(copied.code, Some(0), "{copied:?}");
    assert!(!copied.stdout.contains("zq-app-key"), "{copied:?}");
    assert_eq!(
        read(&home, "config.toml"),
        settings.replace("env:", "secret:")
    );
    let secrets = read(&home, "secrets.toml");
    assert!(secrets.contains("zq-app-key") && secrets.contains("zq-groq-key"));

    let again = import(&[]);
    assert_eq!(again.code, Some(0));
    assert!(again.stdout.contains("nothing to copy"), "{again:?}");
}

/// What `key` does, whether a gateway runs or not.
fn a_key_comes_and_goes(home: &Home) {
    let made = home.run(&["key", "create", "zq-app"]);
    assert_eq!(made.code, Some(0), "{made:?}");
    let key = made
        .stdout
        .split_whitespace()
        .find(|word| word.starts_with("smx_"))
        .unwrap();
    assert!(made.stdout.contains("/v1"), "{made:?}");

    assert_eq!(home.run(&["key", "create", "ZQ-App"]).code, Some(1));
    let list = home.run(&["key", "list"]);
    assert!(list.stdout.contains("zq-app"), "{list:?}");
    assert!(!list.stdout.contains(key), "{list:?}");
    let keys = json(&home.run(&["key", "list", "--json"]));
    assert_eq!(keys["keys"][0]["last_four"], key[key.len() - 4..]);

    assert_eq!(home.run(&["key", "remove", "other", "--yes"]).code, Some(1));
    assert_eq!(home.run(&["key", "remove", "zq-app", "-y"]).code, Some(0));
    let none = home.run(&["key", "list"]);
    assert!(none.stdout.contains("No app has a key"), "{none:?}");
}

#[test]
fn a_key_comes_and_goes_while_a_gateway_runs() {
    let home = Home::new();
    let _serving = home.serve();
    a_key_comes_and_goes(&home);
}

#[test]
fn a_key_comes_and_goes_while_none_runs() {
    a_key_comes_and_goes(&Home::new());
}

/// The models on this computer need no key: nothing asks for one, and nothing
/// is tested. A build without the speech library does not add them.
#[test]
fn this_computer_is_added_without_a_key() {
    let home = Home::new();
    let run = |args: &[&str]| {
        let mut command = home.command(args);
        Ran::of(command.stdin(Stdio::null()).output().unwrap())
    };
    let added = run(&["provider", "add", "local"]);
    if !cfg!(feature = "local-speech") {
        assert_eq!(added.code, Some(1), "{added:?}");
        assert!(added.stderr.contains("built without speech"), "{added:?}");
        return;
    }
    assert_eq!(added.code, Some(0), "{added:?}");
    assert!(added.stdout.contains("local/whisper-turbo"), "{added:?}");
    assert!(added.stdout.contains("speakmux model get"), "{added:?}");
    assert!(read(&home, "config.toml").contains("[providers.local]\nkind = \"local\"\n"));
    assert!(!home.path("secrets.toml").exists());

    let again = run(&["provider", "add", "local"]);
    assert!(again.stderr.contains("is there already"), "{again:?}");
    let keyed = run(&["provider", "add", "local", "--key-env", "ZQ_KEY"]);
    assert!(keyed.stderr.contains("takes no key"), "{keyed:?}");
    let sent = run(&["provider", "add", "local", "--proxy", "direct"]);
    assert!(sent.stderr.contains("no proxy is used"), "{sent:?}");
    let tested = run(&["provider", "test", "local"]);
    assert_eq!(tested.code, Some(0), "{tested:?}");
    assert!(tested.stdout.contains("needs no key"), "{tested:?}");
    let removed = run(&["provider", "remove", "local", "--yes"]);
    assert_eq!(removed.code, Some(0), "{removed:?}");
    assert!(!removed.stdout.contains("Its key"), "{removed:?}");
}
