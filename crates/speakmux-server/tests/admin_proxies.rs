//! The proxies of the settings file at work in a gateway that runs: the test
//! of a key leaves as the key's calls do, a changed proxy is used from the
//! next request on, and no answer holds a proxy's password.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;
mod settings_common;

use serde_json::{Value, json};
use settings_common::Gateway;
use speakmux_core::testkit::{PROXIED_HOST, ProxyScheme, ProxyServer};
use url::Url;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A server that takes every key, and its address.
async fn provider() -> (MockServer, Url) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [] })))
        .mount(&server)
        .await;
    let url = Url::parse(&server.uri()).unwrap();
    (server, url)
}

/// The proxies `a` and `b`, and the entry `far` with a key each. No name
/// server knows its host.
fn settings(a: &ProxyServer, b: &ProxyServer, port: u16) -> String {
    format!(
        "\n[network]\nproxy = \"a\"\n\n[proxies.a]\nurl = \"{}\"\n\n[proxies.b]\nurl = \"{}\"\n\n\
         [providers.far]\nkind = \"openai_compatible\"\n\
         base_url = \"http://{PROXIED_HOST}:{port}/v1\"\n\
         credentials = [\"env:ZQ_LOCAL\", \"env:ZQ_BETA\"]\n\
         key_proxies = {{ \"env:ZQ_BETA\" = \"b\" }}\n",
        a.url(),
        b.url()
    )
}

async fn result(gateway: &Gateway, body: Value) -> Value {
    let answer = gateway.post("/keys/test", &body).await;
    assert_eq!(answer.status(), 200);
    let answer: Value = answer.json().await.unwrap();
    answer["result"].clone()
}

#[tokio::test]
async fn a_key_is_tested_through_the_proxy_its_calls_go_through() {
    let (_server, url) = provider().await;
    let port = url.port().unwrap();
    let a = ProxyServer::start(ProxyScheme::Http, &url, None).await;
    let b = ProxyServer::start(ProxyScheme::Socks5, &url, None).await;
    let gateway = Gateway::start_from(false, true, &settings(&a, &b, port)).await;
    let host = format!("{PROXIED_HOST}:{port}");

    let key = json!({ "service": "far", "key": "env:ZQ_LOCAL" });
    assert_eq!(result(&gateway, key).await, "works");
    assert_eq!((a.asked().len(), b.asked().len()), (1, 0));

    let key = json!({ "service": "far", "key": "env:ZQ_BETA" });
    assert_eq!(result(&gateway, key).await, "works");
    assert_eq!((a.asked().len(), b.asked().len()), (1, 1));

    // A key that is not saved yet leaves as `[network]` says.
    let key = json!({
        "kind": "openai_compatible",
        "base_url": format!("http://{host}/v1"),
        "key": { "env": "ZQ_BETA" }
    });
    assert_eq!(result(&gateway, key).await, "works");
    assert_eq!(a.asked(), [host.clone(), host.clone()]);
    assert_eq!(b.asked(), [host]);
}

#[tokio::test]
async fn a_changed_proxy_is_used_after_the_file_is_read_again() {
    let (_server, url) = provider().await;
    let port = url.port().unwrap();
    let a = ProxyServer::start(ProxyScheme::Http, &url, None).await;
    let b = ProxyServer::start(ProxyScheme::Http, &url, None).await;
    let gateway = Gateway::start_from(false, true, &settings(&a, &b, port)).await;
    let edit = |from: &str, to: &str| {
        let edited = gateway.file().replacen(from, to, 1);
        std::fs::write(gateway.config_path(), edited).unwrap();
    };

    edit("[network]\nproxy = \"a\"", "[network]\nproxy = \"b\"");
    assert_eq!(
        gateway.post("/config/reload", &json!({})).await.status(),
        200
    );

    let key = json!({ "service": "far", "key": "env:ZQ_LOCAL" });
    assert_eq!(result(&gateway, key.clone()).await, "works");
    assert_eq!((a.asked().len(), b.asked().len()), (0, 1));

    // A file whose proxy has no password is refused, and the one that runs
    // stays.
    edit(
        "[proxies.b]\n",
        "[proxies.b]\nusername = \"zq-user\"\npassword = \"env:ZQ_NOT_THERE\"\n",
    );
    let refused = gateway.post("/config/reload", &json!({})).await;
    assert_eq!(refused.status(), 422);
    let refused: Value = refused.json().await.unwrap();
    assert_eq!(
        refused["problems"],
        json!([
            "config.toml: proxy `b`: environment variable `ZQ_NOT_THERE` is not set or is empty"
        ])
    );
    assert_eq!(result(&gateway, key).await, "works");
    assert_eq!((a.asked().len(), b.asked().len()), (0, 2));
}
