//! Testing a key with a call that costs nothing.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::speech::{Credential, OfferedModel, ProviderContext, http_client};
use speakmux_providers::registry::{KeyTest, needs_base_url, test_key};
use url::Url;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "sk-test-0123456789abcdef";

fn context() -> ProviderContext {
    ProviderContext::new(http_client().unwrap(), Credential::new(KEY.to_owned()))
}

async fn tested(status: u16, body: &str) -> KeyTest {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .respond_with(
            ResponseTemplate::new(status)
                .insert_header("content-type", "application/json")
                .set_body_string(body),
        )
        .expect(1)
        .mount(&server)
        .await;
    let base_url = Url::parse(&format!("{}/v1", server.uri())).unwrap();
    test_key("openai_compatible", Some(&base_url), context())
        .await
        .unwrap()
}

#[tokio::test]
async fn a_key_the_list_of_models_accepts_works_with_the_models_listed() {
    assert_eq!(
        tested(200, r#"{"data":[]}"#).await,
        KeyTest::Works(Some(Vec::new()))
    );
    assert_eq!(
        tested(
            200,
            r#"{"object":"list","data":[{"id":"whisper-1"},{"id":"tts-1"},{"id":"whisper-1"}]}"#
        )
        .await,
        KeyTest::Works(Some(vec![
            OfferedModel::named("tts-1"),
            OfferedModel::named("whisper-1"),
        ]))
    );
}

#[tokio::test]
async fn an_answer_that_is_no_list_still_works_without_a_list() {
    assert_eq!(tested(200, "<html>").await, KeyTest::Works(None));
}

#[tokio::test]
async fn a_rejected_key_is_told_apart_and_its_message_holds_no_key() {
    let tested = tested(
        401,
        &format!(r#"{{"error":{{"message":"Invalid API key {KEY}"}}}}"#),
    )
    .await;
    let KeyTest::Rejected(message) = tested else {
        panic!("{tested:?}");
    };
    assert!(!message.contains(KEY), "{message}");
}

#[tokio::test]
async fn another_error_says_it_could_not_tell() {
    let tested = tested(500, "{}").await;
    assert!(matches!(tested, KeyTest::Unknown(_)), "{tested:?}");
}

#[tokio::test]
async fn a_kind_without_its_base_url_is_refused() {
    let refused = test_key("openai_compatible", None, context()).await;
    assert!(refused.is_err());
    assert_eq!(needs_base_url("openai_compatible"), Some(true));
    assert_eq!(needs_base_url("groq"), Some(false));
    assert_eq!(needs_base_url("nope"), None);
}
