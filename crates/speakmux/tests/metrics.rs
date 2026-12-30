//! End-to-end checks of `metrics`: the numbers are turned on while no gateway
//! runs and while one does, a key is shown once, and `/metrics` answers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod home_common;

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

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
    assert!(done(&on).contains("nginx"), "{on:?}");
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

/// A collector that takes every sending, and how many it got.
fn collector() -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let got = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&got);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = BufReader::new(stream.unwrap());
            let mut length = 0;
            let mut line = String::new();
            while stream.read_line(&mut line).unwrap_or(0) > 2 {
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                line.clear();
            }
            let mut body = vec![0; length];
            if length == 0 || stream.read_exact(&mut body).is_err() {
                continue;
            }
            count.fetch_add(1, Ordering::SeqCst);
            let answer = b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
            let _ = stream.get_mut().write_all(answer);
        }
    });
    (url, got)
}

/// The program itself, and not only the library, sends the last numbers, with
/// the settings it ends with.
#[test]
fn the_program_sends_the_last_numbers_when_it_stops() {
    for turned_on_later in [false, true] {
        let home = Home::new();
        let (url, got) = collector();
        let enabled = !turned_on_later;
        let settings = format!(
            "{CONFIG}[metrics]\nenabled = {enabled}\n[metrics.otlp]\nendpoint = \"{url}\"\n\
             interval_seconds = 3600\n"
        );
        std::fs::write(home.path("config.toml"), settings).unwrap();
        let mut gateway = home.serve();
        if turned_on_later {
            done(&home.run(&["metrics", "on"]));
        }
        assert_eq!(got.load(Ordering::SeqCst), 0);

        done(&home.run(&["stop"]));

        assert_eq!(gateway.code(), Some(0));
        assert_eq!(got.load(Ordering::SeqCst), 1, "later: {turned_on_later}");
    }
}
