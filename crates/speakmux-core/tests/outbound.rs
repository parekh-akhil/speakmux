//! The HTTP clients of a configuration, seen through real proxies: what
//! goes through which, and what is said when one refuses.
#![cfg(feature = "testkit")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use speakmux_core::config::{ProxyRoute, load};
use speakmux_core::outbound::{Clients, OutboundError};
use speakmux_core::testkit::{PROXIED_HOST, ProxyScheme, ProxyServer};
use url::Url;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A user name and password with every character an address gives a meaning.
const NAME: &str = "user@office";
const PASSWORD: &str = "p:a/s?s#w%4Ord @+é";

async fn server() -> (MockServer, Url) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string("spoken"))
        .mount(&server)
        .await;
    let url = Url::parse(&server.uri()).unwrap();
    (server, url)
}

/// The clients of a file with the proxy `a` at `url`, with [`NAME`] and
/// `password`.
fn clients(url: &str, password: &str) -> Clients {
    let text =
        format!("[proxies.a]\nurl = \"{url}\"\nusername = \"{NAME}\"\npassword = \"env:PW\"\n");
    let env = BTreeMap::from([("PW".to_owned(), password.to_owned())]);
    Clients::build(&load(&text, "config.toml").unwrap(), &env).unwrap()
}

fn address(port: u16) -> String {
    format!("http://{PROXIED_HOST}:{port}/")
}

#[tokio::test]
async fn both_kinds_of_proxy_carry_a_call_and_look_the_host_up_themselves() {
    let (_server, url) = server().await;
    let port = url.port().unwrap();
    for scheme in [ProxyScheme::Http, ProxyScheme::Socks5] {
        let proxy = ProxyServer::start(scheme, &url, Some((NAME, PASSWORD))).await;
        let clients = clients(&proxy.url(), PASSWORD);

        let client = clients.get(ProxyRoute::Named("a")).unwrap();
        for _ in 0..2 {
            let answer = client.get(address(port)).send().await.unwrap();
            assert_eq!(answer.text().await.unwrap(), "spoken", "{scheme:?}");
        }

        let asked = proxy.asked();
        assert!(!asked.is_empty(), "{scheme:?}");
        for host in asked {
            assert_eq!(host, format!("{PROXIED_HOST}:{port}"), "{scheme:?}");
        }
    }
}

#[tokio::test]
async fn direct_goes_around_every_proxy() {
    let (_server, url) = server().await;
    let proxy = ProxyServer::start(ProxyScheme::Http, &url, None).await;
    let clients = clients(&proxy.url(), PASSWORD);

    let client = clients.get(ProxyRoute::Direct).unwrap();
    let answer = client.get(url).send().await.unwrap();

    assert_eq!(answer.status().as_u16(), 200);
    assert_eq!(proxy.asked(), Vec::<String>::new());
}

#[tokio::test]
async fn an_encrypted_address_is_asked_for_by_its_host_only() {
    let (_server, url) = server().await;
    let proxy = ProxyServer::start(ProxyScheme::Http, &url, None).await;
    let clients = clients(&proxy.url(), PASSWORD);

    // The local server speaks no TLS, so the call fails, after the proxy
    // was asked for the host.
    let client = clients.get(ProxyRoute::Named("a")).unwrap();
    let address = format!("https://{PROXIED_HOST}/secret-path?q=1");
    client.get(address).send().await.unwrap_err();

    assert_eq!(proxy.asked(), [format!("{PROXIED_HOST}:443")]);
}

#[tokio::test]
async fn a_proxy_that_does_not_answer_is_not_gone_around() {
    let (server, url) = server().await;
    let gone = {
        let proxy = ProxyServer::start(ProxyScheme::Http, &url, None).await;
        proxy.url()
    };
    for gone in [gone.clone(), gone.replace("http", "socks5")] {
        let clients = clients(&gone, PASSWORD);
        let client = clients.get(ProxyRoute::Named("a")).unwrap();
        client.get(url.clone()).send().await.unwrap_err();
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[test]
fn every_missing_user_name_and_password_is_named_and_nothing_is_shown() {
    let text = "[proxies.a]\nurl = \"http://a.example\"\nusername = \"env:WHO\"\n\
                password = \"secret:PW\"\n[proxies.b]\nurl = \"http://b.example\"\n\
                username = \"zq-private\"\npassword = \"env:B\"\n";
    let env = BTreeMap::from([("B".to_owned(), "  ".to_owned())]);
    let config = load(text, "config.toml").unwrap();

    let errors = Clients::build(&config, &env).unwrap_err();

    let printed: Vec<_> = errors.iter().map(ToString::to_string).collect();
    assert_eq!(
        printed,
        [
            "proxy `a`: environment variable `WHO` is not set or is empty",
            "proxy `a`: key `PW` is not in the secrets file",
            "proxy `b`: environment variable `B` is not set or is empty",
        ]
    );
    assert!(
        errors
            .iter()
            .all(|error| matches!(error, OutboundError::SecretNotSet { .. }))
    );
}

#[test]
fn debug_output_shows_the_names_of_the_proxies_only() {
    let clients = clients("http://zq-host.example", "zq-password");
    assert_eq!(format!("{clients:?}"), "Clients { proxies: [\"a\"], .. }");
    assert!(clients.get(ProxyRoute::Named("b")).is_none());
}
