//! A provider's own API through the gateway: what reaches the provider, what
//! comes back, what is refused before anything is sent, and what the log and
//! the usage log keep of it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod access_common;
mod server_capture;
mod server_common;
mod server_replay;

use std::time::Duration;

use access_common::Gateway;
use serde_json::json;
use server_capture::capture;
use server_common::{KEY, KEY_VARIABLE, Running, client, env, error_answer};
use speakmux_core::testkit::{PROXIED_HOST, ProxyScheme, ProxyServer};
use speakmux_store::Store;
use speakmux_store::passed::PassedCall;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const VARIABLE: &str = "ZQ_LOCAL";
const PROVIDER_KEY: &str = "zq-provider-key-4242";

/// An entry `local` at `address` that reaches `reach`, and `other`, which has
/// no pass-through.
fn entries(address: &str, reach: &str) -> String {
    format!(
        "\n[providers.local]\nkind = \"openai_compatible\"\nbase_url = \"{address}/v1\"\n\
         credentials = [\"env:{VARIABLE}\"]\npassthrough = \"{reach}\"\n\n\
         [providers.other]\nkind = \"openai_compatible\"\nbase_url = \"{address}/v1\"\n\
         credentials = [\"env:{VARIABLE}\"]\n"
    )
}

async fn gateway(settings: &str, rest: &str) -> Running {
    let text = server_common::server_config(settings, rest);
    Running::start_with(&text, &env(&[(VARIABLE, PROVIDER_KEY)])).await
}

/// A provider that answers every request with `answer`.
async fn provider(answer: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(answer)
        .mount(&server)
        .await;
    server
}

/// Sends `request` as it is written, and gives the whole answer.
async fn raw(gateway: &Running, request: &str) -> String {
    let mut stream = TcpStream::connect(gateway.addr).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(20), stream.read_to_end(&mut answer))
        .await
        .unwrap();
    String::from_utf8_lossy(&answer).into_owned()
}

#[tokio::test]
async fn the_provider_gets_its_own_key_and_nothing_of_the_gateways() {
    let (log, _guard) = capture();
    let answer = ResponseTemplate::new(200)
        .set_body_raw("the provider's own words", "text/html")
        .append_header("x-request-id", "abc")
        .append_header("set-cookie", "a=b")
        .append_header("access-control-allow-origin", "*")
        .append_header("x-echo", PROVIDER_KEY);
    let provider = provider(answer).await;
    let gateway = gateway("", &entries(&provider.uri(), "speech")).await;
    let url = gateway.url("/passthrough/local/audio/speech?model=a%20b&x=1");
    for (name, value) in [
        ("authorization", format!("Bearer {KEY}")),
        ("authorization", format!("Token {KEY}")),
        ("x-goog-api-key", KEY.to_owned()),
        ("x-api-key-id", KEY.to_owned()),
    ] {
        let answer = client()
            .post(&url)
            .header(name, value)
            .header("content-type", "application/json")
            .header("cookie", "speakmux_session=zq-session")
            .header("x-forwarded-for", "10.0.0.7")
            .header("x-mine", KEY)
            .body("{\"input\":\"zq-private-words\"}")
            .send()
            .await
            .unwrap();

        assert_eq!(answer.status(), 200, "{name}");
        let headers = answer.headers();
        assert_eq!(headers["x-request-id"], "abc");
        assert_eq!(headers["content-type"], "text/html");
        assert_eq!(headers["x-content-type-options"], "nosniff");
        assert!(
            headers["content-security-policy"]
                .to_str()
                .unwrap()
                .contains("sandbox")
        );
        for gone in ["set-cookie", "access-control-allow-origin", "x-echo"] {
            assert!(!headers.contains_key(gone), "{gone}");
        }
        assert_eq!(answer.text().await.unwrap(), "the provider's own words");
    }

    let seen = provider.received_requests().await.unwrap();
    assert_eq!(seen.len(), 4);
    for request in &seen {
        assert_eq!(request.url.path(), "/v1/audio/speech");
        assert_eq!(request.url.query(), Some("model=a%20b&x=1"));
        assert_eq!(request.body, b"{\"input\":\"zq-private-words\"}");
        let keys: Vec<_> = request.headers.get_all("authorization").iter().collect();
        assert_eq!(keys, [&format!("Bearer {PROVIDER_KEY}")]);
        let all = format!("{:?}", request.headers);
        for secret in [KEY, "zq-session", "10.0.0.7"] {
            assert!(!all.contains(secret), "{all}");
        }
    }

    gateway.stop().await.unwrap();
    let lines = log.lines().join("\n");
    assert!(
        lines.contains("method=POST path=/passthrough/{provider}/{*path} status=200")
            && lines.contains("provider=\"local\" endpoint=\"/audio/speech\""),
        "{lines}"
    );
    for hidden in [KEY, PROVIDER_KEY, "zq-private-words", "a%20b", "a b"] {
        assert!(!lines.contains(hidden), "{lines}");
    }
}

#[tokio::test]
async fn nothing_leaves_for_a_call_that_is_refused() {
    let (_log, _guard) = capture();
    let provider = provider(ResponseTemplate::new(200)).await;
    let gateway = gateway("", &entries(&provider.uri(), "speech")).await;
    let get = |path: &str| client().get(gateway.url(path)).bearer_auth(KEY);

    for path in [
        "/passthrough/other/models",
        "/passthrough/nobody/models",
        "/passthrough/LOCAL/models",
        "/passthrough/local/files",
        "/passthrough/local/audio/speech",
        "/passthrough/local/",
        "/passthrough/local",
        "/passthrough",
    ] {
        error_answer(get(path).send().await.unwrap(), 404, "not_found").await;
        // A browser that opens one gets no page of the gateway's either.
        let opened = get(path).header("accept", "text/html").send().await;
        error_answer(opened.unwrap(), 404, "not_found").await;
    }
    for query in [
        "key=a",
        "api_key=a",
        "%6bey=a",
        "x=1&access_token=a",
        "$httpMethod=DELETE",
    ] {
        let path = format!("/passthrough/local/models?{query}");
        error_answer(get(&path).send().await.unwrap(), 400, "invalid_request").await;
    }
    let upgrade = get("/passthrough/local/models")
        .header("connection", "upgrade")
        .header("upgrade", "websocket");
    let body = error_answer(upgrade.send().await.unwrap(), 400, "unsupported_capability").await;
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("/v1/realtime")
    );
    let options = client()
        .request(
            reqwest::Method::OPTIONS,
            gateway.url("/passthrough/local/models"),
        )
        .bearer_auth(KEY);
    error_answer(options.send().await.unwrap(), 405, "method_not_allowed").await;

    // Written by hand, since a client's library tidies such paths.
    for path in [
        "/passthrough/local/audio/../files",
        "/passthrough/local/models/..%2f..%2ffiles",
        "/passthrough/local/models/%2e%2e/%2e%2e/files",
        "/passthrough/local//evil.example/v1/models",
        "/passthrough/local/models/a%252e",
        "/passthrough/local/models/..;/files",
        "/passthrough/local/models%00",
        "/passthrough/%6cocal/models",
        "//passthrough/local/models",
        "/v1/../passthrough/local/models",
    ] {
        let request = format!(
            "GET {path} HTTP/1.1\r\nhost: x\r\nauthorization: Bearer {KEY}\r\nconnection: close\r\n\r\n"
        );
        let answer = raw(&gateway, &request).await;
        assert!(answer.starts_with("HTTP/1.1 404 "), "{path}: {answer}");
    }

    let keyless = client().get(gateway.url("/passthrough/local/models"));
    error_answer(keyless.send().await.unwrap(), 401, "invalid_api_key").await;
    for (name, value) in [
        ("authorization", "Bearer wrong"),
        ("x-goog-api-key", "wrong"),
        ("x-api-key-id", "wrong"),
        ("api-key", KEY),
    ] {
        let wrong = client()
            .get(gateway.url("/passthrough/local/models"))
            .header(name, value);
        error_answer(wrong.send().await.unwrap(), 401, "invalid_api_key").await;
    }
    // The provider's header is no key anywhere else.
    let elsewhere = client()
        .get(gateway.url("/v1/models"))
        .header("x-goog-api-key", KEY);
    error_answer(elsewhere.send().await.unwrap(), 401, "invalid_api_key").await;

    let large = client()
        .post(gateway.url("/passthrough/local/audio/speech"))
        .bearer_auth(KEY)
        .body(vec![b'a'; 1025]);
    error_answer(large.send().await.unwrap(), 413, "input_too_large").await;

    assert!(provider.received_requests().await.unwrap().is_empty());
    gateway.stop().await.unwrap();
}

#[tokio::test]
async fn all_reaches_the_rest_of_the_account() {
    let (log, _guard) = capture();
    let provider = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/files/abc"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&provider)
        .await;
    let gateway = gateway("", &entries(&provider.uri(), "all")).await;

    let answer = client()
        .delete(gateway.url("/passthrough/local/files/abc"))
        .bearer_auth(KEY)
        .send()
        .await
        .unwrap();

    assert_eq!(answer.status(), 204);
    gateway.stop().await.unwrap();
    let lines = log.lines().join("\n");
    assert!(lines.contains("endpoint=\"(other)\""), "{lines}");
    assert!(!lines.contains("abc"), "{lines}");
}

#[tokio::test]
async fn an_error_of_the_provider_is_passed_on_and_a_redirect_is_not() {
    let (_log, _guard) = capture();
    let refused = provider(
        ResponseTemplate::new(429)
            .set_body_string("slow down")
            .append_header("retry-after", "7"),
    )
    .await;
    let limited = gateway("", &entries(&refused.uri(), "speech")).await;
    let models = |gateway: &Running| {
        client()
            .get(gateway.url("/passthrough/local/models"))
            .bearer_auth(KEY)
            .send()
    };
    let answer = models(&limited).await.unwrap();
    assert_eq!(answer.status(), 429);
    assert_eq!(answer.headers()["retry-after"], "7");
    assert_eq!(answer.text().await.unwrap(), "slow down");
    assert_eq!(refused.received_requests().await.unwrap().len(), 1);

    let elsewhere = provider(ResponseTemplate::new(200)).await;
    let moved = provider(
        ResponseTemplate::new(307).append_header("location", format!("{}/a", elsewhere.uri())),
    )
    .await;
    let redirected = gateway("", &entries(&moved.uri(), "speech")).await;
    let answer = models(&redirected).await.unwrap();
    assert!(!answer.headers().contains_key("location"));
    let body = error_answer(answer, 502, "provider_error").await;
    assert!(!body.to_string().contains(&elsewhere.uri()));
    assert!(elsewhere.received_requests().await.unwrap().is_empty());

    limited.stop().await.unwrap();
    redirected.stop().await.unwrap();
}

#[tokio::test]
async fn a_call_goes_through_the_proxy_of_the_entry() {
    let (_log, _guard) = capture();
    let provider = provider(ResponseTemplate::new(200).set_body_string("through")).await;
    let url = reqwest::Url::parse(&provider.uri()).unwrap();
    let user = ("zq-user", "zq-proxy-word");
    let proxy = ProxyServer::start(ProxyScheme::Http, &url, Some(user)).await;
    let address = format!("http://{PROXIED_HOST}:{}", url.port().unwrap());
    let entries =
        entries(&address, "speech").replacen("passthrough", "proxy = \"office\"\npassthrough", 1);
    let ask = |gateway: &Running| {
        client()
            .get(gateway.url("/passthrough/local/models"))
            .bearer_auth(KEY)
            .send()
    };
    for (password, status) in [("zq-proxy-word", 200), ("zq-wrong", 502)] {
        let rest = format!(
            "\n[proxies.office]\nurl = \"{}\"\nusername = \"zq-user\"\n\
             password = \"env:ZQ_PROXY\"\n{entries}",
            proxy.url()
        );
        let text = server_common::server_config("", &rest);
        let env = env(&[(VARIABLE, PROVIDER_KEY), ("ZQ_PROXY", password)]);
        let gateway = Running::start_with(&text, &env).await;
        let answer = ask(&gateway).await.unwrap();
        // A proxy's 407 is the gateway's trouble, not an answer of the
        // provider.
        assert_eq!(answer.status(), status);
        assert!(!answer.headers().contains_key("proxy-authenticate"));
        gateway.stop().await.unwrap();
    }
    assert_eq!(provider.received_requests().await.unwrap().len(), 1);
}

/// A provider that reads one request, writes `begin`, and gives the
/// connection to the test.
async fn by_hand(begin: &'static str) -> (String, tokio::task::JoinHandle<TcpStream>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let served = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut read = Vec::new();
        while !read.windows(4).any(|part| part == b"\r\n\r\n") {
            assert_ne!(stream.read_buf(&mut read).await.unwrap(), 0);
        }
        stream.write_all(begin.as_bytes()).await.unwrap();
        stream
    });
    (address, served)
}

/// Whether the gateway closes its connection to the provider.
async fn is_closed(stream: &mut TcpStream) -> bool {
    let mut rest = [0; 16];
    let read = tokio::time::timeout(Duration::from_secs(20), stream.read(&mut rest)).await;
    matches!(read.unwrap(), Ok(0) | Err(_))
}

/// The rows of the store in `folder`, once there is one: the log writes in
/// batches, a second apart at most.
async fn rows(folder: &tempfile::TempDir) -> Vec<PassedCall> {
    let store = Store::open(&folder.path().join("speakmux.db")).unwrap();
    for _ in 0..200 {
        let rows = store.passed_calls(0, u64::MAX, 10).unwrap();
        if !rows.is_empty() {
            return rows;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the usage log kept no call");
}

/// A gateway with a store.
async fn with_store(settings: &str, rest: &str) -> Gateway {
    let auth = format!("keys = [\"env:{KEY_VARIABLE}\"]");
    Gateway::start_with(&auth, settings, rest, &[(VARIABLE, PROVIDER_KEY)]).await
}

fn get(gateway: &Gateway, key: &str) -> reqwest::RequestBuilder {
    client()
        .get(gateway.server.url("/passthrough/local/models"))
        .bearer_auth(key)
}

#[tokio::test]
async fn an_answer_is_sent_on_as_it_comes_and_ends_when_the_app_leaves() {
    let (_log, _guard) = capture();
    let begin = "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n5\r\nfirst\r\n";
    let (address, served) = by_hand(begin).await;
    let gateway = with_store("", &entries(&address, "speech")).await;

    let mut answer = get(&gateway, KEY).send().await.unwrap();
    assert_eq!(answer.chunk().await.unwrap().unwrap(), "first");
    let mut stream = served.await.unwrap();
    drop(answer);

    assert!(is_closed(&mut stream).await);
    let row = rows(&gateway.folder).await.remove(0);
    assert_eq!((row.status, row.outcome.as_str()), (200, "client_closed"));
    assert_eq!(row.bytes_out, 5);
}

#[tokio::test]
async fn an_answer_that_breaks_off_is_not_ended_as_a_whole_one() {
    let (_log, _guard) = capture();
    let begin = "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n5\r\nfirst\r\n";
    let (address, served) = by_hand(begin).await;
    let gateway = with_store("", &entries(&address, "speech")).await;

    let mut answer = get(&gateway, KEY).send().await.unwrap();
    assert_eq!(answer.chunk().await.unwrap().unwrap(), "first");
    drop(served.await.unwrap());

    assert!(answer.chunk().await.is_err());
    let row = rows(&gateway.folder).await.remove(0);
    assert_eq!(row.outcome, "stream_broken");
}

#[tokio::test]
async fn a_provider_that_goes_quiet_is_not_waited_for() {
    let (_log, _guard) = capture();
    let begin = "HTTP/1.1 200 OK\r\ncontent-length: 10\r\n\r\nfirst";
    let (address, served) = by_hand(begin).await;
    let rest = format!(
        "[streaming]\nidle_timeout_ms = 1000\n{}",
        entries(&address, "speech")
    );
    let paused = with_store("", &rest).await;
    let mut answer = get(&paused, KEY).send().await.unwrap();
    assert_eq!(answer.headers()["content-length"], "10");
    assert_eq!(answer.chunk().await.unwrap().unwrap(), "first");
    assert!(answer.chunk().await.is_err());
    drop(served.await.unwrap());

    let (address, served) = by_hand("").await;
    let silent = with_store("direct_deadline_ms = 1000", &entries(&address, "speech")).await;
    let answer = get(&silent, KEY).send().await.unwrap();
    error_answer(answer, 504, "provider_timeout").await;
    drop(served.await.unwrap());
    let row = rows(&silent.folder).await.remove(0);
    assert_eq!(
        (row.status, row.outcome.as_str()),
        (504, "provider_timeout")
    );
}

#[tokio::test]
async fn an_app_that_leaves_before_the_answer_has_a_row_too() {
    let (_log, _guard) = capture();
    let (address, served) = by_hand("").await;
    let gateway = with_store("", &entries(&address, "speech")).await;
    let asked = tokio::spawn(get(&gateway, KEY).send());
    let mut stream = served.await.unwrap();
    asked.abort();
    assert!(is_closed(&mut stream).await);
    let row = rows(&gateway.folder).await.remove(0);
    assert_eq!((row.status, row.outcome.as_str()), (499, "client_closed"));
}

#[tokio::test]
async fn an_access_key_needs_leave_and_its_calls_carry_its_name() {
    let (_log, _guard) = capture();
    let provider = provider(ResponseTemplate::new(200).set_body_string("{}")).await;
    let gateway = with_store("", &entries(&provider.uri(), "speech")).await;
    let (id, key) = gateway.make("Reader").await;

    // It learns nothing of the providers either.
    for name in ["local", "other", "nobody"] {
        let path = format!("/passthrough/{name}/models");
        let refused = client()
            .get(gateway.server.url(&path))
            .bearer_auth(&key)
            .send();
        error_answer(refused.await.unwrap(), 403, "passthrough_not_allowed").await;
    }
    assert!(provider.received_requests().await.unwrap().is_empty());

    let gateway = &gateway;
    let edit = |body: serde_json::Value| async move {
        let answer = gateway.edit(id, &body).await;
        assert_eq!(answer.status(), 200);
        answer.json::<serde_json::Value>().await.unwrap()
    };
    let changed = edit(json!({ "name": "Listener", "pass_through": true })).await;
    assert_eq!(
        (&changed["name"], &changed["pass_through"], &changed["on"]),
        (&json!("Listener"), &json!(true), &json!(true))
    );
    // Another change leaves it as it is.
    assert_eq!(edit(json!({ "on": true })).await["pass_through"], true);
    assert_eq!(get(gateway, &key).send().await.unwrap().status(), 200);

    let rows = rows(&gateway.folder).await;
    assert_eq!(rows.len(), 1, "a refused call has no row");
    let row = &rows[0];
    assert_eq!(row.app.as_deref(), Some("Listener"));
    assert_eq!(row.app_key, Some(id));
    assert_eq!(
        (
            row.service.as_str(),
            row.method.as_str(),
            row.endpoint.as_str()
        ),
        ("local", "GET", "/models")
    );
    assert_eq!(
        (row.outcome.as_str(), row.bytes_in, row.bytes_out),
        ("ok", 0, 2)
    );

    // Off again from the next request on.
    edit(json!({ "pass_through": false })).await;
    let refused = get(gateway, &key).send().await.unwrap();
    error_answer(refused, 403, "passthrough_not_allowed").await;
}

#[tokio::test]
async fn a_service_is_switched_from_the_page_and_usage_counts_its_calls_apart() {
    let (_log, _guard) = capture();
    let provider = provider(ResponseTemplate::new(200).set_body_string("{}")).await;
    let gateway = with_store("", &entries(&provider.uri(), "off")).await;
    let switch = |reach: &str| {
        gateway.save(json!([
            { "op": "service_passthrough", "service": "local", "passthrough": reach }
        ]))
    };
    let reach = || async {
        let services = gateway.read("/services").await;
        let local = services.as_array().unwrap().iter();
        let mut local = local.filter(|service| service["name"] == "local");
        local.next().unwrap()["passthrough"].clone()
    };
    let status = || async { get(&gateway, KEY).send().await.unwrap().status().as_u16() };

    assert_eq!((reach().await, status().await), (json!("off"), 404));
    assert_eq!(switch("speech").await.status(), 200);
    assert_eq!((reach().await, status().await), (json!("speech"), 200));
    assert_eq!(switch("all").await.status(), 200);
    assert_eq!((reach().await, status().await), (json!("all"), 200));
    assert_eq!(switch("everything").await.status(), 400);
    assert_eq!(switch("off").await.status(), 200);
    assert_eq!((reach().await, status().await), (json!("off"), 404));

    let mut usage = gateway.read("/usage").await;
    for _ in 0..200 {
        if usage["passed"][0]["calls"] == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        usage = gateway.read("/usage").await;
    }
    assert_eq!(
        usage["passed"],
        json!([{
            "service": "local", "app": KEY_VARIABLE, "calls": 2, "failures": 0,
            "bytes_in": 0, "bytes_out": 4,
        }])
    );
    assert_eq!(usage["total"]["requests"], 0);
}

#[tokio::test]
async fn without_authentication_only_this_computer_may_call() {
    let (_log, _guard) = capture();
    let provider = provider(ResponseTemplate::new(200)).await;
    let text = format!(
        "[server]\nlisten = \"127.0.0.1:0\"\n\n[server.auth]\nenabled = false\n{}",
        entries(&provider.uri(), "speech")
    );
    let gateway = Running::start_with(&text, &env(&[(VARIABLE, PROVIDER_KEY)])).await;
    let ask = || client().get(gateway.url("/passthrough/local/models"));

    assert_eq!(ask().send().await.unwrap().status(), 200);
    for (name, value) in [
        ("origin", "https://evil.example"),
        ("sec-fetch-site", "cross-site"),
    ] {
        let from_a_site = ask().header(name, value).send();
        assert_eq!(from_a_site.await.unwrap().status(), 403, "{name}");
    }
    let rebound = ask().header("host", "evil.example").send();
    assert_eq!(rebound.await.unwrap().status(), 403);

    assert_eq!(provider.received_requests().await.unwrap().len(), 1);
    gateway.stop().await.unwrap();
}
