//! End-to-end checks of the ways out: which proxy a gateway uses with a
//! proxy in its environment and with one in its settings.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod home_common;

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use home_common::{CONFIG, Home, Ran};

/// The variables that name a proxy, or an exception to it.
const VARIABLES: [&str; 8] = [
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "ALL_PROXY",
    "all_proxy",
    "NO_PROXY",
    "no_proxy",
];

/// An HTTP proxy that answers each request itself, with an empty list of
/// models, and keeps its first line.
struct Proxy {
    url: String,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Proxy {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&asked);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let first = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                seen.lock().unwrap().push(first);
                let answer = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n\
                              content-length: 11\r\nconnection: close\r\n\r\n{\"data\":[]}";
                stream.write_all(answer.as_bytes()).unwrap();
            }
        });
        Self { url, asked }
    }

    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }
}

/// Tests the key of a provider that no name server knows, with `settings`
/// and with `environment` as the proxy of the environment.
fn test_key(settings: &str, environment: &Proxy) -> Ran {
    let home = Home::new();
    let config = format!(
        "{CONFIG}[providers.far]\nkind = \"openai_compatible\"\n\
         base_url = \"http://provider.invalid/v1\"\ncredentials = [\"env:ZQ_KEY\"]\n{settings}"
    );
    std::fs::write(home.path("config.toml"), config).unwrap();
    let mut command = home.command(&["provider", "test", "far"]);
    for variable in VARIABLES {
        command.env_remove(variable);
    }
    command
        .env("ZQ_KEY", "zq-key-0123456789")
        .env("HTTP_PROXY", &environment.url);
    Ran::of(command.output().unwrap())
}

#[test]
fn a_named_proxy_or_none_is_used_in_place_of_the_environments() {
    const LINE: &str = "GET http://provider.invalid/v1/models HTTP/1.1";
    let (environment, named) = (Proxy::new(), Proxy::new());

    let ran = test_key("", &environment);
    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert_eq!(environment.asked(), [LINE]);

    let table = format!("[proxies.named]\nurl = \"{}\"\n", named.url);
    let ran = test_key(&format!("proxy = \"named\"\n{table}"), &environment);
    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert_eq!(named.asked(), [LINE]);
    let ran = test_key(
        &format!("[network]\nproxy = \"named\"\n{table}"),
        &environment,
    );
    assert_eq!(ran.code, Some(0), "{ran:?}");
    assert_eq!(named.asked(), [LINE]);

    // No proxy at all, so the provider is not found.
    let ran = test_key("proxy = \"direct\"\n", &environment);
    assert_eq!(ran.code, Some(1), "{ran:?}");
    assert!(named.asked().is_empty());
    assert!(environment.asked().is_empty());
}
