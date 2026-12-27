//! The conformance kit's servers: the replay server with its path prefix and
//! its delay, and the capture server that turns a live answer into a
//! recording.
#![cfg(feature = "testkit")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use bytes::Bytes;
use speakmux_core::speech::{Credential, http_client, http_client_from};
use speakmux_core::testkit::{Recording, capture, replay, save, silent};
use tokio::net::TcpSocket;
use url::Url;
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, ResponseTemplate};

const LIVE_KEY: &str = "live-key-123";

fn recording(name: &str, status: u16, headers: &[(&str, &str)], body: &[u8]) -> Recording {
    Recording {
        name: name.into(),
        status,
        headers: headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body: Bytes::copy_from_slice(body),
        note: None,
    }
}

/// The same address as `url`, with another path.
fn at(url: &Url, path: &str) -> Url {
    let mut moved = url.clone();
    moved.set_path(path);
    moved
}

/// A local server that stands in for a provider and gives `answer` to
/// everything.
async fn upstream(answer: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(any()).respond_with(answer).mount(&server).await;
    server
}

fn upstream_base(server: &MockServer, path: &str) -> Url {
    Url::parse(&format!("{}{path}", server.uri())).unwrap()
}

/// A local address nothing listens on, for as long as the socket is kept.
///
/// The socket has the port but does not listen, so a connection is refused
/// and no server of another test can be given the same port meanwhile.
fn closed_port() -> (TcpSocket, Url) {
    let socket = TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let port = socket.local_addr().unwrap().port();
    let url = Url::parse(&format!("http://127.0.0.1:{port}/v1")).unwrap();
    (socket, url)
}

#[tokio::test]
async fn replay_answers_with_the_recorded_status_headers_and_body() {
    let body = [0x52, 0x49, 0x46, 0x46, 0x00, 0xff];
    let headers = [("content-type", "audio/wav"), ("retry-after", "7")];
    let server = replay(&recording("error_quota", 429, &headers, &body)).await;

    let response = http_client()
        .unwrap()
        .post(server.url().join("audio/speech").unwrap())
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 429);
    assert_eq!(response.headers()["content-type"], "audio/wav");
    assert_eq!(response.headers()["retry-after"], "7");
    assert_eq!(response.bytes().await.unwrap().as_ref(), body);
}

#[tokio::test]
async fn replay_remembers_the_last_request_without_header_values() {
    let server = replay(&recording("stt_sync", 200, &[], b"{}")).await;
    assert!(server.last_request().is_none());

    let client = http_client().unwrap();
    client.get(server.url()).send().await.unwrap();
    client
        .post(server.url().join("audio?model=a%20b").unwrap())
        .header("authorization", "Bearer secret-value")
        .body("payload")
        .send()
        .await
        .unwrap();

    let seen = server.last_request().unwrap();
    assert_eq!(seen.method, "POST");
    assert_eq!(seen.path, "/v1/audio");
    assert_eq!(seen.query.as_deref(), Some("model=a%20b"));
    assert!(seen.header_names.contains(&"authorization".to_owned()));
    assert_eq!(seen.body.as_ref(), b"payload");
    let shown = format!("{seen:?}");
    assert!(!shown.contains("secret-value"), "{shown}");
    assert!(!shown.contains("payload"), "{shown}");
    assert_eq!(seen.fields(), [("model".to_owned(), "a b".to_owned())]);
}

#[tokio::test]
async fn a_silent_server_answers_404_and_remembers_the_request() {
    let server = silent().await;
    assert!(server.last_request().is_none());

    let response = http_client()
        .unwrap()
        .get(server.url())
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 404);
    assert_eq!(server.last_request().unwrap().method, "GET");
}

#[tokio::test]
async fn the_base_url_of_every_server_ends_with_the_v1_prefix() {
    let replayed = replay(&recording("stt_sync", 200, &[], b"{}")).await;
    let quiet = silent().await;
    let (_port, nowhere) = closed_port();
    let capturing = capture(nowhere).await;

    for url in [replayed.url(), quiet.url(), capturing.url()] {
        assert_eq!(url.scheme(), "http");
        assert_eq!(url.host_str(), Some("127.0.0.1"));
        assert_eq!(url.path(), "/v1/");
    }
}

#[tokio::test]
async fn replay_answers_404_outside_its_prefix_and_still_remembers_the_request() {
    let server = replay(&recording("stt_sync", 200, &[], b"{}")).await;
    let client = http_client().unwrap();

    for path in ["/audio/speech", "/v1", "/", "/v2/audio/speech"] {
        let response = client.post(at(&server.url(), path)).send().await.unwrap();
        assert_eq!(response.status().as_u16(), 404, "{path}");
        assert_eq!(server.last_request().unwrap().path, path);
    }

    let inside = at(&server.url(), "/v1/audio/speech");
    assert_eq!(client.post(inside).send().await.unwrap().status(), 200);
}

#[tokio::test]
async fn a_delayed_replay_answers_late() {
    let delay = Duration::from_millis(300);
    let server = replay(&recording("stt_sync", 200, &[], b"{}"))
        .await
        .delayed(delay);

    let started = Instant::now();
    let response = http_client()
        .unwrap()
        .get(server.url())
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 200);
    assert!(started.elapsed() >= delay, "{:?}", started.elapsed());
}

#[tokio::test]
async fn a_delayed_server_outlasts_a_short_client_timeout() {
    let builder = reqwest::Client::builder().timeout(Duration::from_millis(50));
    let client = http_client_from(builder).unwrap();

    let replayed = replay(&recording("stt_sync", 200, &[], b"{}"))
        .await
        .delayed(Duration::from_millis(500));
    let error = client.get(replayed.url()).send().await.unwrap_err();
    assert!(error.is_timeout(), "{error:?}");

    let quiet = silent().await.delayed(Duration::from_millis(500));
    let error = client.get(quiet.url()).send().await.unwrap_err();
    assert!(error.is_timeout(), "{error:?}");
}

#[tokio::test]
async fn capture_forwards_the_request_below_the_upstream_path() {
    let provider = upstream(ResponseTemplate::new(200).set_body_string("ok")).await;
    let client = http_client().unwrap();

    for base in ["/openai/v1", "/openai/v1/"] {
        let server = capture(upstream_base(&provider, base)).await;
        let response = client
            .post(server.url().join("audio/speech?voice=a%20b&n=1").unwrap())
            .header("authorization", format!("Bearer {LIVE_KEY}"))
            .header("content-type", "application/json")
            .body(r#"{"input":"hello"}"#)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 200, "{base}");

        let received = provider.received_requests().await.unwrap();
        let seen = received.last().unwrap();
        assert_eq!(seen.method.as_str(), "POST");
        assert_eq!(seen.url.path(), "/openai/v1/audio/speech", "{base}");
        assert_eq!(seen.url.query(), Some("voice=a%20b&n=1"));
        assert_eq!(seen.headers["authorization"], format!("Bearer {LIVE_KEY}"));
        assert_eq!(seen.headers["content-type"], "application/json");
        assert_eq!(seen.body, br#"{"input":"hello"}"#);
    }
}

#[tokio::test]
async fn capture_forwards_to_an_upstream_with_no_path() {
    let provider = upstream(ResponseTemplate::new(204)).await;
    let server = capture(upstream_base(&provider, "")).await;

    let response = http_client()
        .unwrap()
        .get(server.url().join("models").unwrap())
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 204);
    let received = provider.received_requests().await.unwrap();
    assert_eq!(received.last().unwrap().url.path(), "/models");
}

#[tokio::test]
async fn capture_returns_the_upstream_answer_and_keeps_it_as_a_recording() {
    let body: Vec<u8> = (0..=255).collect();
    let answer = ResponseTemplate::new(429)
        .insert_header("content-type", "audio/wav")
        .insert_header("retry-after", "7")
        .insert_header("x-ratelimit-remaining-requests", "0")
        .insert_header("x-request-id", "req_123")
        .append_header("set-cookie", "a=1")
        .append_header("set-cookie", "b=2")
        .set_body_bytes(body.clone());
    let provider = upstream(answer).await;
    let server = capture(upstream_base(&provider, "/v1")).await;
    assert!(server.last_recording("error_quota").is_none());

    let response = http_client()
        .unwrap()
        .post(server.url().join("audio/speech").unwrap())
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 429);
    assert_eq!(response.headers()["content-type"], "audio/wav");
    assert_eq!(response.headers()["retry-after"], "7");
    assert_eq!(response.headers()["x-request-id"], "req_123");
    assert_eq!(response.headers().get_all("set-cookie").iter().count(), 2);
    assert_eq!(response.bytes().await.unwrap().as_ref(), body);

    let mut kept = server.last_recording("error_quota").unwrap();
    kept.headers.sort();
    let expected = [
        ("content-type", "audio/wav"),
        ("retry-after", "7"),
        ("x-ratelimit-remaining-requests", "0"),
    ];
    assert_eq!(kept, recording("error_quota", 429, &expected, &body));
}

#[tokio::test]
async fn capture_keeps_an_encoded_body_as_the_bytes_the_caller_received() {
    let encoded = [0x1f, 0x8b, 0x08, 0x00, 0xff, 0x00];
    let answer = ResponseTemplate::new(200)
        .insert_header("content-encoding", "gzip")
        .set_body_bytes(encoded.to_vec());
    let provider = upstream(answer).await;
    let server = capture(upstream_base(&provider, "/v1")).await;

    let response = http_client()
        .unwrap()
        .get(server.url().join("audio/speech").unwrap())
        .header("accept-encoding", "gzip")
        .send()
        .await
        .unwrap();
    let received = response.bytes().await.unwrap();

    assert_eq!(received.as_ref(), encoded);
    assert_eq!(
        server.last_recording("tts_synthesis").unwrap().body,
        received
    );
    let forwarded = provider.received_requests().await.unwrap();
    assert!(!forwarded[0].headers.contains_key("accept-encoding"));
}

#[tokio::test]
async fn capture_never_stores_a_request_header() {
    let provider = upstream(ResponseTemplate::new(200).set_body_string("{}")).await;
    let server = capture(upstream_base(&provider, "/v1")).await;
    http_client()
        .unwrap()
        .post(server.url().join("audio/transcriptions").unwrap())
        .header("authorization", format!("Bearer {LIVE_KEY}"))
        .header("x-ratelimit-probe", LIVE_KEY)
        .send()
        .await
        .unwrap();

    let kept = server.last_recording("stt_sync").unwrap();
    assert!(!format!("{kept:?}").contains(LIVE_KEY), "{kept:?}");

    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("testkit_servers_capture");
    save(&dir, &kept, &Credential::new(LIVE_KEY.to_owned())).unwrap();
    let stored = fs::read_to_string(dir.join("stt_sync.json")).unwrap();
    assert!(!stored.contains(LIVE_KEY), "{stored}");
}

#[tokio::test]
async fn capture_does_not_forward_a_request_outside_its_prefix() {
    let provider = upstream(ResponseTemplate::new(200)).await;
    let server = capture(upstream_base(&provider, "/v1")).await;

    let outside = at(&server.url(), "/audio/speech");
    let response = http_client().unwrap().get(outside).send().await.unwrap();

    assert_eq!(response.status().as_u16(), 404);
    assert!(provider.received_requests().await.unwrap().is_empty());
    assert!(server.last_recording("stt_sync").is_none());
}

#[tokio::test]
async fn capture_keeps_the_last_answer_and_forgets_it_when_a_call_fails() {
    let provider = upstream(ResponseTemplate::new(200).set_body_string("first")).await;
    let server = capture(upstream_base(&provider, "/v1")).await;
    let client = http_client().unwrap();
    let url = server.url().join("audio/speech").unwrap();

    client.get(url.clone()).send().await.unwrap();
    provider.reset().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(200).set_body_string("second"))
        .mount(&provider)
        .await;
    client.get(url).send().await.unwrap();
    assert_eq!(
        server.last_recording("stt_sync").unwrap().body.as_ref(),
        b"second"
    );

    let outside = at(&server.url(), "/elsewhere");
    client.get(outside).send().await.unwrap();
    assert!(server.last_recording("stt_sync").is_none());
}

#[tokio::test]
async fn capture_answers_502_when_the_upstream_cannot_be_reached() {
    let (_port, nowhere) = closed_port();
    let server = capture(nowhere).await;

    let response = http_client()
        .unwrap()
        .get(server.url().join("audio/speech").unwrap())
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 502);
    let said = response.text().await.unwrap();
    assert!(said.contains("upstream"), "{said}");
    assert!(server.last_recording("stt_sync").is_none());
}
