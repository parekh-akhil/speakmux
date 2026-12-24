//! The credential's header, the errors of a failed send, `retry-after` and
//! redaction, as every HTTP adapter uses them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::net::TcpListener;
use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderValue, RETRY_AFTER};
use speakmux_core::config::{ProxyRoute, load};
use speakmux_core::outbound::Clients;
use speakmux_core::speech::{ErrorKind, Refusal, http_client, http_client_from};
use speakmux_core::testkit::{PROXIED_HOST, ProxyScheme, ProxyServer};
use url::Url;

use super::{PROXY_REFUSED_USER, from_send, header_value, redact, retry_after};

#[test]
fn the_value_is_the_prefix_and_the_credential_and_is_sensitive() {
    for (prefix, expected) in [
        ("Bearer ", "Bearer key-abc.123_XYZ"),
        ("Token ", "Token key-abc.123_XYZ"),
        ("", "key-abc.123_XYZ"),
    ] {
        let value = header_value(prefix, "key-abc.123_XYZ").unwrap();

        assert_eq!(value.as_bytes(), expected.as_bytes(), "{prefix:?}");
        assert!(value.is_sensitive(), "{prefix:?}");
        assert!(!format!("{value:?}").contains("key-abc"), "{prefix:?}");
    }
}

#[test]
fn an_empty_credential_is_refused_with_a_fixed_auth_message() {
    for prefix in ["Bearer ", "Token ", ""] {
        let error = header_value(prefix, "").unwrap_err();

        assert_eq!(error.kind(), ErrorKind::Auth, "{prefix:?}");
        assert_eq!(
            error.refusal(),
            Some(Refusal::Other(
                "no credential is set for this provider, so nothing was sent"
            )),
            "{prefix:?}"
        );
    }
}

#[test]
fn a_credential_that_cannot_be_a_header_is_refused_without_repeating_it() {
    for unusable in [
        "zqx1\nzqx2",
        "zqx1\rzqx2",
        "zqx1\u{0}zqx2",
        "zqx1\u{7f}zqx2",
    ] {
        for prefix in ["Bearer ", "Token ", ""] {
            let error = header_value(prefix, unusable).unwrap_err();

            assert_eq!(error.kind(), ErrorKind::Auth, "{unusable:?}");
            assert!(error.refusal().is_some(), "{unusable:?}");
            assert!(
                !format!("{error} {error:?}").contains("zqx"),
                "{unusable:?}"
            );
        }
    }
}

fn headers_with_retry_after(value: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(RETRY_AFTER, HeaderValue::from_str(value).unwrap());
    headers
}

#[test]
fn a_whole_number_of_seconds_is_a_wait() {
    for (said, seconds) in [("7", 7), (" 30 ", 30), ("0", 0)] {
        let wait = retry_after(&headers_with_retry_after(said));

        assert_eq!(wait, Some(Duration::from_secs(seconds)), "{said:?}");
    }
}

#[test]
fn anything_else_is_no_wait() {
    for said in ["1.5", "-3", "soon", "Wed, 21 Oct 2026 07:28:00 GMT", ""] {
        assert_eq!(
            retry_after(&headers_with_retry_after(said)),
            None,
            "{said:?}"
        );
    }
    assert_eq!(retry_after(&HeaderMap::new()), None);
}

#[test]
fn every_occurrence_of_the_credential_is_redacted() {
    assert_eq!(
        redact("key abc rejected; abc again", "abc"),
        "key [redacted] rejected; [redacted] again"
    );
    assert_eq!(redact("no such model", ""), "no such model");
    assert_eq!(redact("no such model", "abc"), "no such model");
}

/// A port on 127.0.0.1 that nothing listens on once this returns.
fn closed_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

#[tokio::test]
async fn a_refused_connection_is_a_transport_error_that_names_no_url() {
    let url = format!(
        "http://127.0.0.1:{}/v1/listen?keyterm=secret-term",
        closed_port()
    );

    let failure = http_client().unwrap().get(&url).send().await.unwrap_err();
    let error = from_send(&failure);

    assert_eq!(error.kind(), ErrorKind::Transport);
    assert_eq!(error.to_string(), "could not connect to the provider");
    let shown = format!("{error} {error:?}");
    for private in ["127.0.0.1", "secret-term", "listen", "http"] {
        assert!(!shown.contains(private), "{private}");
    }
}

#[tokio::test]
async fn a_request_that_takes_too_long_is_a_timeout_error() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!(
        "http://{}/v1/speak?model=secret-model",
        listener.local_addr().unwrap()
    );
    let client =
        http_client_from(reqwest::Client::builder().timeout(Duration::from_millis(50))).unwrap();

    let failure = client.get(&url).send().await.unwrap_err();
    let error = from_send(&failure);

    assert_eq!(error.kind(), ErrorKind::Timeout);
    assert_eq!(error.to_string(), "the request to the provider timed out");
    assert!(!format!("{error:?}").contains("secret-model"));
    drop(listener);
}

/// What is said of a call to an `https://` address through the proxy at
/// `proxy`, with a wrong password. It must name neither.
async fn said_through(proxy: &str) -> String {
    let text =
        format!("[proxies.zq]\nurl = \"{proxy}\"\nusername = \"zq-user\"\npassword = \"env:PW\"\n");
    let env = BTreeMap::from([("PW".to_owned(), "zq-wrong".to_owned())]);
    let clients = Clients::build(&load(&text, "config.toml").unwrap(), &env).unwrap();
    let client = clients.get(ProxyRoute::Named("zq")).unwrap();

    let url = format!("https://{PROXIED_HOST}/v1/zq-path");
    let error = from_send(&client.get(url).send().await.unwrap_err());

    assert_eq!(error.kind(), ErrorKind::Transport);
    let shown = format!("{error} {error:?}");
    for private in ["zq", "127.0.0.1", PROXIED_HOST, "http"] {
        assert!(!shown.contains(private), "{private}: {shown}");
    }
    error.to_string()
}

/// The words that tell a proxy's refusal apart are those of the library that
/// makes the connection. This fails when an update of it changes them.
#[tokio::test]
async fn a_proxy_that_does_not_carry_a_request_is_said_to_be_the_cause() {
    let server = Url::parse(&format!("http://127.0.0.1:{}", closed_port())).unwrap();
    let user = Some(("zq-user", "zq-right"));

    let http = ProxyServer::start(ProxyScheme::Http, &server, user).await;
    assert_eq!(said_through(&http.url()).await, PROXY_REFUSED_USER);
    assert_eq!(http.asked(), ["refused"]);

    let socks = ProxyServer::start(ProxyScheme::Socks5, &server, user).await;
    let through = "could not connect to the provider through the proxy";
    assert_eq!(said_through(&socks.url()).await, through);
    assert_eq!(socks.asked(), ["refused"]);

    let gone = format!("127.0.0.1:{}", closed_port());
    assert_eq!(
        said_through(&format!("http://{gone}")).await,
        "could not connect to the proxy"
    );
    assert_eq!(said_through(&format!("socks5://{gone}")).await, through);

    // The proxy is fine, and cannot reach the provider.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let refusing = format!("http://{}", listener.local_addr().unwrap());
    let answer = tokio::spawn(async move {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let (mut client, _) = listener.accept().await.unwrap();
        let _ = client.read(&mut [0; 4_096]).await.unwrap();
        let refusal = b"HTTP/1.1 502 Bad Gateway\r\ncontent-length: 0\r\n\r\n";
        client.write_all(refusal).await.unwrap();
    });
    assert_eq!(
        said_through(&refusing).await,
        "the proxy could not connect to the provider"
    );
    answer.await.unwrap();
}
