//! The capture server at its edges: a redirecting upstream, a query on the
//! upstream's base URL and a multipart request body.
#![cfg(feature = "testkit")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use reqwest::redirect::Policy;
use speakmux_core::speech::{http_client, http_client_from};
use speakmux_core::testkit::capture;
use url::Url;
use wiremock::matchers::{any, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A local server that stands in for a provider and gives `answer` to
/// everything.
async fn upstream(answer: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(any()).respond_with(answer).mount(&server).await;
    server
}

fn upstream_base(server: &MockServer, path_and_query: &str) -> Url {
    Url::parse(&format!("{}{path_and_query}", server.uri())).unwrap()
}

#[tokio::test]
async fn capture_hands_a_redirect_back_and_records_it_without_following_it() {
    let provider = MockServer::start().await;
    let moved = ResponseTemplate::new(307)
        .insert_header("location", "/v1/elsewhere")
        .insert_header("content-type", "text/plain")
        .set_body_string("moved");
    Mock::given(path("/v1/audio/speech"))
        .respond_with(moved)
        .mount(&provider)
        .await;
    Mock::given(path("/v1/elsewhere"))
        .respond_with(ResponseTemplate::new(200).set_body_string("followed"))
        .mount(&provider)
        .await;
    let server = capture(upstream_base(&provider, "/v1")).await;
    let client = http_client_from(reqwest::Client::builder().redirect(Policy::none())).unwrap();

    let response = client
        .post(server.url().join("audio/speech").unwrap())
        .body("payload")
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 307);
    assert_eq!(response.headers()["location"], "/v1/elsewhere");
    assert_eq!(response.text().await.unwrap(), "moved");
    let received = provider.received_requests().await.unwrap();
    assert_eq!(received.len(), 1, "the redirect was followed");
    assert_eq!(received[0].url.path(), "/v1/audio/speech");
    let kept = server.last_recording("redirect").unwrap();
    assert_eq!(kept.status, 307);
    assert_eq!(kept.body.as_ref(), b"moved");
    let content_type = ("content-type".to_owned(), "text/plain".to_owned());
    assert_eq!(kept.headers, [content_type]);
}

#[tokio::test]
async fn capture_keeps_the_query_of_the_upstream_and_adds_the_request_query() {
    let provider = upstream(ResponseTemplate::new(200)).await;
    let client = http_client().unwrap();
    let cases = [
        (
            "/v1?api-version=2",
            "audio/speech?voice=a%20b&n=1",
            Some("api-version=2&voice=a%20b&n=1"),
        ),
        (
            "/v1/?api-version=2&x=y",
            "audio/speech",
            Some("api-version=2&x=y"),
        ),
        ("/v1", "audio/speech?n=1", Some("n=1")),
        ("/v1", "audio/speech", None),
    ];

    for (base, request, expected) in cases {
        let server = capture(upstream_base(&provider, base)).await;

        let response = client
            .get(server.url().join(request).unwrap())
            .send()
            .await
            .unwrap();

        assert_eq!(response.status().as_u16(), 200, "{base} {request}");
        let received = provider.received_requests().await.unwrap();
        let seen = received.last().unwrap();
        assert_eq!(seen.url.path(), "/v1/audio/speech", "{base} {request}");
        assert_eq!(seen.url.query(), expected, "{base} {request}");
    }
}

#[tokio::test]
async fn capture_joins_an_empty_query_without_a_stray_separator() {
    let provider = upstream(ResponseTemplate::new(200)).await;
    let client = http_client().unwrap();
    let cases = [
        ("/v1?", "audio/speech?n=1", Some("n=1")),
        ("/v1?api-version=2", "audio/speech?", Some("api-version=2")),
        ("/v1?", "audio/speech?", None),
    ];

    for (base, request, expected) in cases {
        let server = capture(upstream_base(&provider, base)).await;

        let response = client
            .get(server.url().join(request).unwrap())
            .send()
            .await
            .unwrap();

        assert_eq!(response.status().as_u16(), 200, "{base} {request}");
        let received = provider.received_requests().await.unwrap();
        let seen = received.last().unwrap();
        assert_eq!(seen.url.path(), "/v1/audio/speech", "{base} {request}");
        assert_eq!(seen.url.query(), expected, "{base} {request}");
    }
}

#[tokio::test]
async fn capture_forwards_a_multipart_body_byte_for_byte() {
    let provider = upstream(ResponseTemplate::new(200).set_body_string("{}")).await;
    let server = capture(upstream_base(&provider, "/v1")).await;
    let content_type = "multipart/form-data; boundary=speakmux-boundary-7f3a";
    let clip: Vec<u8> = (0..=255)
        .chain([0x0d, 0x0a, 0x2d, 0x2d, 0x00, 0xff])
        .collect();
    let mut body = Vec::new();
    body.extend_from_slice(b"--speakmux-boundary-7f3a\r\n");
    body.extend_from_slice(b"Content-Disposition: form-data; name=\"model\"\r\n\r\n");
    body.extend_from_slice(b"whisper-test\r\n");
    body.extend_from_slice(b"--speakmux-boundary-7f3a\r\n");
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\n",
    );
    body.extend_from_slice(b"Content-Type: audio/wav\r\n\r\n");
    body.extend_from_slice(&clip);
    body.extend_from_slice(b"\r\n--speakmux-boundary-7f3a--\r\n");

    let response = http_client()
        .unwrap()
        .post(server.url().join("audio/transcriptions").unwrap())
        .header("content-type", content_type)
        .body(body.clone())
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 200);
    let received = provider.received_requests().await.unwrap();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].headers["content-type"], content_type);
    assert_eq!(received[0].body, body);
}
