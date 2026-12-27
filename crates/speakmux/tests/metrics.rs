//! End-to-end checks of `metrics`: the numbers are turned on while no gateway
//! runs and while one does, a key is shown once, and `/metrics` answers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod home_common;

use home_common::{CONFIG, Home, Ran};

/// The output of a command that did what it was asked.
fn done(ran: &Ran) -> &str {
    assert_eq!(ran.code, Some(0), "{ran:?}");
    &ran.stdout
}

/// The status and the text of `/metrics` of the gateway at `url`.
fn read(url: &str, key: Option<&str>) -> (u16, String) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let client = speakmux_core::speech::http_client().unwrap();
        let mut request = client.get(format!("{url}/metrics"));
        if let Some(key) = key {
            request = request.bearer_auth(key);
        }
        let answer = request.send().await.unwrap();
        (answer.status().as_u16(), answer.text().await.unwrap())
    })
}

#[test]
fn they_are_turned_on_and_a_key_opens_them() {
    let home = Home::new();
    std::fs::write(home.path("config.toml"), CONFIG).unwrap();
    let config = || std::fs::read_to_string(home.path("config.toml")).unwrap();

    let off = home.run(&["metrics", "status"]);
    assert!(done(&off).contains("The metrics are off."), "{off:?}");
    let on = home.run(&["metrics", "on"]);
    assert!(done(&on).contains("programs on this computer"), "{on:?}");
    assert!(config().contains("[metrics]\nenabled = true\n"));

    let _gateway = home.serve();
    let url = home.status()["url"].as_str().unwrap().to_owned();
    let (status, text) = read(&url, None);
    assert_eq!(status, 200);
    assert!(text.contains("speakmux_build_info"), "{text}");

    let made = home.run(&["metrics", "key"]);
    let key = done(&made)
        .split_whitespace()
        .find(|word| word.starts_with("smxmetrics_"))
        .unwrap()
        .to_owned();
    assert!(config().contains("key = \"secret:METRICS_KEY\""));
    assert!(!config().contains(&key));
    assert_eq!(read(&url, None).0, 401);
    assert_eq!(read(&url, Some(&key)).0, 200);
    let status = home.run(&["metrics", "status", "--json"]);
    assert!(done(&status).contains("secret:METRICS_KEY"), "{status:?}");
    assert!(!status.stdout.contains(&key));

    done(&home.run(&["metrics", "key", "--remove"]));
    assert_eq!(read(&url, None).0, 200);
    done(&home.run(&["metrics", "off"]));
    assert_ne!(read(&url, None).0, 200);
}
