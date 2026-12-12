//! The capture server's wait for its upstream, tested with a short one.
#![allow(clippy::unwrap_used)]

use std::time::Duration;

use url::Url;
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::{UPSTREAM_TIMEOUT, capture_with_timeout};
use crate::speech::http_client;

#[test]
fn the_capture_server_waits_a_minute_for_its_upstream() {
    assert_eq!(UPSTREAM_TIMEOUT, Duration::from_secs(60));
}

#[tokio::test]
async fn an_upstream_that_does_not_answer_in_time_gets_504_and_nothing_is_kept() {
    let slow = ResponseTemplate::new(200)
        .set_body_string("late")
        .set_delay(Duration::from_millis(500));
    let provider = MockServer::start().await;
    Mock::given(any()).respond_with(slow).mount(&provider).await;
    let upstream = Url::parse(&format!("{}/v1", provider.uri())).unwrap();
    let server = capture_with_timeout(upstream, Duration::from_millis(50)).await;

    let response = http_client()
        .unwrap()
        .get(server.url().join("audio/speech").unwrap())
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 504);
    let said = response.text().await.unwrap();
    assert!(said.contains("in time"), "{said}");
    assert!(server.last_recording("stt_sync").is_none());
}
