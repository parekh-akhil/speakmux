//! Which way the calls of a provider entry's keys leave: each through the
//! proxy the configuration names for it, and what a proxy's refusal does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use bytes::Bytes;
use serde_json::json;
use speakmux_core::config::load;
use speakmux_core::routing::chain::Chain;
use speakmux_core::routing::time::FixedJitter;
use speakmux_core::speech::{AudioFormat, AudioInput, SttDetail, SttRequest};
use speakmux_core::testkit::{PROXIED_HOST, ProxyScheme, ProxyServer};
use speakmux_providers::registry::targets;
use url::Url;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

fn env() -> BTreeMap<String, String> {
    [
        ("ONE", "zq-one"),
        ("TWO", "zq-two"),
        ("THREE", "zq-three"),
        ("PW", "zq-pw"),
    ]
    .map(|(name, value)| (name.to_owned(), value.to_owned()))
    .into()
}

fn request() -> SttRequest {
    SttRequest {
        model: String::new(),
        audio: AudioInput {
            bytes: Bytes::from_static(b"RIFF\x24\x00\x00\x00WAVEfmt "),
            format: AudioFormat::Wav,
        },
        language: None,
        prompt: None,
        detail: SttDetail::Text,
    }
}

async fn server() -> (MockServer, Url) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "text": "heard" })))
        .mount(&server)
        .await;
    let url = Url::parse(&server.uri()).unwrap();
    (server, url)
}

/// The route `listen` of a file with `proxies` and the entry `local` at
/// `base_url`, with `more` in the entry.
fn chain(proxies: &str, base_url: &str, more: &str) -> Chain {
    let text = format!(
        "{proxies}[providers.local]\nkind = \"openai_compatible\"\nbase_url = \"{base_url}\"\n\
         strategy = \"round_robin\"\n{more}\n\
         [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\
         [[chains.listen.steps]]\ntargets = [\"local/m\"]\n"
    );
    let config = load(&text, "config.toml").unwrap();
    let providers = targets(&config, &env()).unwrap().providers();
    Chain::from_config(&config, "listen", &providers).unwrap()
}

#[tokio::test]
async fn each_key_leaves_through_its_own_proxy_and_the_rest_through_the_entrys() {
    let (server, url) = server().await;
    let port = url.port().unwrap();
    let a = ProxyServer::start(ProxyScheme::Http, &url, None).await;
    let b = ProxyServer::start(ProxyScheme::Socks5, &url, None).await;
    let proxies = format!(
        "[network]\nproxy = \"nowhere\"\n[proxies.nowhere]\nurl = \"http://127.0.0.1:1\"\n\
         [proxies.a]\nurl = \"{}\"\n[proxies.b]\nurl = \"{}\"\n",
        a.url(),
        b.url()
    );
    let chain = chain(
        &proxies,
        &format!("http://127.0.0.1:{port}/v1"),
        "credentials = [\"env:ONE\", \"env:TWO\", \"env:THREE\"]\nproxy = \"a\"\n\
         key_proxies = { \"env:TWO\" = \"b\", \"env:THREE\" = \"direct\" }",
    );

    for _ in 0..3 {
        chain
            .transcribe(request(), &FixedJitter(1.0))
            .await
            .unwrap();
    }

    let host = format!("127.0.0.1:{port}");
    assert_eq!(a.asked(), std::slice::from_ref(&host));
    assert_eq!(b.asked(), [host]);
    assert_eq!(server.received_requests().await.unwrap().len(), 3);
}

#[tokio::test]
async fn a_proxys_refusal_is_not_taken_for_a_rejected_key_and_the_next_key_is_tried() {
    let (_server, url) = server().await;
    let port = url.port().unwrap();
    let user = Some(("zq-user", "zq-right"));
    let refusing = ProxyServer::start(ProxyScheme::Http, &url, user).await;
    let open = ProxyServer::start(ProxyScheme::Http, &url, None).await;
    let proxies = format!(
        "[proxies.refusing]\nurl = \"{}\"\nusername = \"zq-user\"\npassword = \"env:PW\"\n\
         [proxies.open]\nurl = \"{}\"\n",
        refusing.url(),
        open.url()
    );
    // An `http://` address: the proxy answers 407 in the provider's place.
    let chain = chain(
        &proxies,
        &format!("http://{PROXIED_HOST}:{port}/v1"),
        "credentials = [\"env:ONE\", \"env:TWO\"]\nproxy = \"refusing\"\n\
         key_proxies = { \"env:TWO\" = \"open\" }",
    );

    let routed = chain
        .transcribe(request(), &FixedJitter(1.0))
        .await
        .unwrap();

    assert_eq!(routed.value.text, "heard");
    assert_eq!(routed.target.credential, 1);
    assert_eq!(routed.attempts[0].outcome, Err("provider_error"));
    assert_eq!(routed.attempts[0].status(), Some(407));
    assert!(refusing.asked().iter().all(|asked| asked == "refused"));
}

#[test]
fn a_missing_password_is_reported_and_names_no_entry() {
    let text = "[proxies.a]\nurl = \"http://a.example\"\nusername = \"u\"\n\
                password = \"env:NOT_THERE\"\n";
    let config = load(text, "config.toml").unwrap();

    let errors = targets(&config, &env()).unwrap_err().to_string();

    assert_eq!(
        errors,
        "proxy `a`: environment variable `NOT_THERE` is not set or is empty"
    );
}
