//! Tests of the language model client, against a server that answers as the
//! chat completions API is documented to.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{Value, json};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use speakmux_core::speech::http_client;

use super::*;

const HELLO: &str = "data: {\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\
\"content\":\"\"},\"finish_reason\":null}]}\n\n\
data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Hel\"},\"finish_reason\":null}]}\n\n\
data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"lo.\"},\"finish_reason\":null}]}\n\n\
data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
data: {\"choices\":[],\"usage\":{\"total_tokens\":9}}\n\n\
data: [DONE]\n\n";

fn events(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body.to_owned(), "text/event-stream; charset=utf-8")
}

async fn model(answer: ResponseTemplate, key: Option<&str>) -> (MockServer, ChatModel) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(answer)
        .mount(&server)
        .await;
    let address = Url::parse(&format!("{}/v1/chat/completions", server.uri())).unwrap();
    let http = http_client().unwrap();
    let key = key.map(|key| Credential::new(key.to_owned()));
    let model = ChatModel::new(http, address, "llama3.2".to_owned(), key);
    (server, model)
}

fn asked() -> Vec<Message> {
    vec![
        Message::new(Role::System, "Be short."),
        Message::new(Role::User, "Hi"),
    ]
}

async fn whole(mut answer: Answer) -> Result<String, ProviderError> {
    let mut text = String::new();
    while let Some(piece) = answer.next().await? {
        assert!(!piece.is_empty());
        text.push_str(&piece);
    }
    Ok(text)
}

#[tokio::test]
async fn an_answer_comes_in_pieces() {
    let (server, model) = model(events(HELLO), Some("k-1")).await;

    let answer = model.answer(&asked()).await.unwrap();

    assert_eq!(whole(answer).await.unwrap(), "Hello.");
    let sent = server.received_requests().await.unwrap();
    assert_eq!(sent[0].headers["authorization"], "Bearer k-1");
    let body: Value = sent[0].body_json().unwrap();
    assert_eq!(
        body,
        json!({
            "model": "llama3.2",
            "stream": true,
            "messages": [
                {"role": "system", "content": "Be short."},
                {"role": "user", "content": "Hi"},
            ],
        })
    );
}

#[tokio::test]
async fn without_a_key_no_key_is_sent() {
    let (server, model) = model(events(HELLO), None).await;
    model.answer(&asked()).await.unwrap();
    let sent = server.received_requests().await.unwrap();
    assert!(!sent[0].headers.contains_key("authorization"));
}

#[tokio::test]
async fn a_refusal_says_what_kind_and_repeats_nothing() {
    for (status, kind) in [
        (401, ErrorKind::Auth),
        (404, ErrorKind::InvalidRequest),
        (422, ErrorKind::InvalidRequest),
        (429, ErrorKind::Quota),
        (504, ErrorKind::Timeout),
        (500, ErrorKind::Upstream),
    ] {
        let body = json!({"error": {"message": "bad key k-1"}});
        let answer = ResponseTemplate::new(status).set_body_json(body);
        let (_server, model) = model(answer, Some("k-1")).await;
        let error = model.answer(&asked()).await.unwrap_err();
        assert_eq!((error.kind(), error.status()), (kind, Some(status)));
        assert!(!error.message().contains("k-1"), "{}", error.message());
    }
}

#[tokio::test]
async fn an_answer_that_is_no_stream_is_refused() {
    let answer = ResponseTemplate::new(200).set_body_json(json!({"choices": []}));
    let (_server, model) = model(answer, None).await;
    let error = model.answer(&asked()).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidResponse);
}

#[tokio::test]
async fn an_answer_that_fails_or_breaks_off_midway_is_an_error() {
    let begun = "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n";
    for (rest, kind) in [
        ("", ErrorKind::Transport),
        (
            "data: {\"error\":{\"message\":\"out of memory\"}}\n\n",
            ErrorKind::Upstream,
        ),
        ("data: {\n\n", ErrorKind::InvalidResponse),
    ] {
        let (_server, model) = model(events(&format!("{begun}{rest}")), None).await;
        let mut answer = model.answer(&asked()).await.unwrap();
        assert_eq!(answer.next().await.unwrap().as_deref(), Some("Hel"));
        assert_eq!(answer.next().await.unwrap_err().kind(), kind);
    }
}

#[tokio::test]
async fn a_server_that_leaves_out_the_last_event_has_still_finished() {
    let body = HELLO.replace("data: [DONE]\n\n", "");
    let (_server, model) = model(events(&body), None).await;
    let answer = model.answer(&asked()).await.unwrap();
    assert_eq!(whole(answer).await.unwrap(), "Hello.");
}

#[test]
fn what_is_said_is_not_in_debug_output() {
    let message = Message::new(Role::User, "my pin is 1234");
    assert!(!format!("{message:?}").contains("1234"));
}

#[tokio::test]
async fn the_header_asks_for_events() {
    let server = MockServer::start().await;
    Mock::given(header("accept", "text/event-stream"))
        .respond_with(events(HELLO))
        .mount(&server)
        .await;
    let http = http_client().unwrap();
    let address = Url::parse(&server.uri()).unwrap();
    let model = ChatModel::new(http, address, "m".to_owned(), None);
    assert!(model.answer(&asked()).await.is_ok());
}
