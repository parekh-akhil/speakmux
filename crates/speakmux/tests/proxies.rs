//! End-to-end checks of the ways out: which proxy a gateway uses with a
//! proxy in its environment and with one in its settings, and `proxy`, which
//! chooses it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod home_common;

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::process::Stdio;
use std::sync::{Arc, Mutex};

use home_common::{CONFIG, GOOD, Home, OTHER, Provider, Ran};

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

/// Runs a command with `line` on its standard input. Its output never holds
/// the line. A command that refuses its arguments may end before it reads.
fn piped(home: &Home, args: &[&str], line: &str) -> Ran {
    let mut child = home
        .command(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Err(error) = writeln!(child.stdin.take().unwrap(), "{line}") {
        assert_eq!(error.kind(), std::io::ErrorKind::BrokenPipe);
    }
    let ran = Ran::of(child.wait_with_output().unwrap());
    assert!(!ran.stdout.contains(line), "{ran:?}");
    assert!(!ran.stderr.contains(line), "{ran:?}");
    ran
}

fn done(ran: &Ran) -> &str {
    assert_eq!(ran.code, Some(0), "{ran:?}");
    &ran.stdout
}

/// What `proxy` does, whether a gateway runs or not.
fn a_proxy_comes_is_used_and_goes(home: &Home) {
    let config = || std::fs::read_to_string(home.path("config.toml")).unwrap();
    let office = Proxy::new();

    let added = piped(
        home,
        &[
            "proxy",
            "add",
            "office",
            "--url",
            &office.url,
            "--username",
            "zq-user",
            "--password-stdin",
        ],
        "zq-proxy-password",
    );
    assert!(
        done(&added).contains("speakmux proxy use office"),
        "{added:?}"
    );
    assert!(config().contains("password = \"secret:OFFICE_PROXY_PASSWORD\""));
    assert!(!config().contains("zq-proxy-password"));

    // A provider that is added through it, and tested through it first.
    let far = [
        "provider",
        "add",
        "openai_compatible",
        "--name",
        "far",
        "--base-url",
        "http://provider.invalid/v1",
        "--stt-model",
        "zq-stt",
        "--key-stdin",
        "--proxy",
        "office",
    ];
    done(&piped(home, &far, GOOD));
    assert_eq!(
        office.asked().len(),
        2,
        "tested before and after it is saved"
    );
    let listed = home.run(&["provider", "list"]);
    assert!(
        done(&listed).contains("Proxy           office"),
        "{listed:?}"
    );
    let near = Provider::new().add(home, OTHER, &["--stt-model", "zq-stt", "--proxy", "direct"]);
    done(&near);

    let listed = home.run(&["proxy", "list"]);
    let text = done(&listed);
    for line in [
        "Signs in   with a user name and a password",
        "except far: through office",
        "except local: directly",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
    assert!(!text.contains("zq-user"), "{text}");

    let used = home.run(&["proxy", "remove", "office", "--yes"]);
    assert_eq!(used.code, Some(1));
    assert!(used.stderr.contains("service `far`"), "{used:?}");

    done(&home.run(&["proxy", "use", "office"]));
    done(&home.run(&["proxy", "use", "--reset", "--provider", "far"]));
    done(&home.run(&[
        "proxy",
        "use",
        "direct",
        "--provider",
        "local",
        "--key",
        "LOCAL_API_KEY",
    ]));
    assert!(config().contains("key_proxies = { \"secret:LOCAL_API_KEY\" = \"direct\" }"));
    done(&home.run(&["provider", "test", "far"]));
    assert_eq!(office.asked().len(), 1);
    let unknown = home.run(&["proxy", "use", "nope"]);
    assert_eq!(unknown.code, Some(1));
    assert!(unknown.stderr.contains("no proxy `nope`"), "{unknown:?}");

    done(&home.run(&["proxy", "use", "direct"]));
    done(&home.run(&["proxy", "remove", "office", "--yes"]));
    let listed = home.run(&["proxy", "list", "--json"]);
    let listed: serde_json::Value = serde_json::from_str(done(&listed)).unwrap();
    assert_eq!(listed["proxies"], serde_json::json!([]));
    assert_eq!(listed["network"], "direct");
}

#[test]
fn a_proxy_comes_is_used_and_goes_while_a_gateway_runs() {
    let home = Home::new();
    let _serving = home.serve();
    a_proxy_comes_is_used_and_goes(&home);
    assert_eq!(home.status()["state"], "running");
}

#[test]
fn a_proxy_comes_is_used_and_goes_while_none_runs() {
    a_proxy_comes_is_used_and_goes(&Home::new());
}

#[test]
fn a_password_without_a_user_name_and_an_address_with_one_are_refused() {
    let home = Home::new();
    let add = ["proxy", "add", "office", "--url"];

    let address = home.run(&[&add[..], &["http://zq-user:zq-pw@proxy.example"]].concat());
    assert_eq!(address.code, Some(1), "{address:?}");
    assert!(!address.stderr.contains("zq-"), "{address:?}");

    let nameless = [&add[..], &["http://proxy.example", "--password-stdin"]].concat();
    let nameless = piped(&home, &nameless, "zq-proxy-password");
    assert_eq!(nameless.code, Some(1));
    assert!(nameless.stderr.contains("--username"), "{nameless:?}");
}
