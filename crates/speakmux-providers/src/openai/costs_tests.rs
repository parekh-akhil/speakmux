#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{Value, json};
use speakmux_core::speech::{Credential, ErrorKind, http_client};
use url::Url;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::{DayCost, daily_costs, is_transcription};

const KEY: &str = "zq-openai-admin-key-0b0b";
const DAY_ONE: u64 = 1_766_275_200; // 2025-12-21 00:00 UTC
const DAY_TWO: u64 = DAY_ONE + 86_400;

fn result(line_item: &str, key: &str, usd: f64) -> Value {
    json!({ "object": "organization.costs.result",
            "amount": { "value": usd, "currency": "usd" },
            "line_item": line_item, "api_key_id": key, "project_id": null })
}

fn page(buckets: &[(u64, Vec<Value>)], next: Option<&str>) -> Value {
    let data: Vec<Value> = buckets
        .iter()
        .map(|(start, results)| {
            json!({ "object": "bucket", "start_time": start, "end_time": start + 86_400,
                    "results": results })
        })
        .collect();
    json!({ "object": "page", "data": data, "has_more": next.is_some(), "next_page": next })
}

async fn read(
    server: &MockServer,
    key_id: Option<&str>,
) -> Result<Vec<DayCost>, speakmux_core::speech::ProviderError> {
    let base = Url::parse(&format!("{}/v1", server.uri())).unwrap();
    let key = Credential::new(KEY.to_owned());
    daily_costs(
        &http_client().unwrap(),
        &base,
        &key,
        DAY_ONE + 3_600,
        7,
        key_id,
    )
    .await
}

fn json_answer(status: u16, body: &Value) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_string(), "application/json")
}

#[tokio::test]
async fn only_speech_to_text_counts_and_every_day_has_an_entry() {
    let server = MockServer::start().await;
    let body = page(
        &[
            (
                DAY_ONE,
                vec![
                    result("gpt-transcribe, input", "key_A", 0.25),
                    result("GPT-5.5 input", "key_A", 9.0),
                    result("Whisper", "key_B", 0.5),
                ],
            ),
            (DAY_TWO, vec![result("Image generation", "key_A", 2.0)]),
        ],
        None,
    );
    Mock::given(method("GET"))
        .and(path("/v1/organization/costs"))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .and(query_param("start_time", DAY_ONE.to_string().as_str()))
        .and(query_param("bucket_width", "1d"))
        .and(query_param("limit", "7"))
        .respond_with(json_answer(200, &body))
        .mount(&server)
        .await;

    let costs = read(&server, None).await.unwrap();

    assert_eq!(
        costs,
        [
            DayCost {
                start: DAY_ONE,
                usd: 0.75
            },
            DayCost {
                start: DAY_TWO,
                usd: 0.0
            },
        ]
    );
    let seen = &server.received_requests().await.unwrap()[0];
    let query = seen.url.query().unwrap();
    assert!(
        query.contains("group_by=line_item&group_by=api_key_id"),
        "{query}"
    );
}

#[tokio::test]
async fn with_a_key_id_only_that_keys_costs_count() {
    let server = MockServer::start().await;
    let body = page(
        &[(
            DAY_ONE,
            vec![
                result("gpt-transcribe, input", "key_A", 0.25),
                result("gpt-transcribe, input", "key_B", 0.5),
            ],
        )],
        None,
    );
    Mock::given(path("/v1/organization/costs"))
        .respond_with(json_answer(200, &body))
        .mount(&server)
        .await;

    let costs = read(&server, Some("key_B")).await.unwrap();

    assert_eq!(
        costs,
        [DayCost {
            start: DAY_ONE,
            usd: 0.5
        }]
    );
}

#[tokio::test]
async fn the_next_page_is_followed() {
    let server = MockServer::start().await;
    let first = page(
        &[(DAY_ONE, vec![result("gpt-transcribe", "key_A", 0.25)])],
        Some("p2"),
    );
    let second = page(
        &[(DAY_TWO, vec![result("gpt-transcribe", "key_A", 0.5)])],
        None,
    );
    Mock::given(path("/v1/organization/costs"))
        .and(query_param("page", "p2"))
        .respond_with(json_answer(200, &second))
        .mount(&server)
        .await;
    Mock::given(path("/v1/organization/costs"))
        .respond_with(json_answer(200, &first))
        .with_priority(10)
        .mount(&server)
        .await;

    let costs = read(&server, None).await.unwrap();

    assert_eq!(
        costs,
        [
            DayCost {
                start: DAY_ONE,
                usd: 0.25
            },
            DayCost {
                start: DAY_TWO,
                usd: 0.5
            },
        ]
    );
}

#[tokio::test]
async fn another_currency_and_a_missing_amount_are_left_out() {
    let server = MockServer::start().await;
    let body = json!({ "object": "page", "has_more": false, "next_page": null, "data": [
        { "start_time": DAY_ONE, "results": [
            { "amount": { "value": 3.0, "currency": "eur" }, "line_item": "gpt-transcribe" },
            { "line_item": "gpt-transcribe" },
            { "amount": { "value": 0.1 }, "line_item": "gpt-transcribe" },
        ] },
    ] });
    Mock::given(path("/v1/organization/costs"))
        .respond_with(json_answer(200, &body))
        .mount(&server)
        .await;

    let costs = read(&server, None).await.unwrap();

    assert_eq!(
        costs,
        [DayCost {
            start: DAY_ONE,
            usd: 0.1
        }]
    );
}

#[tokio::test]
async fn refusals_keep_their_kinds_and_never_repeat_the_key() {
    for (status, kind) in [
        (401, ErrorKind::Auth),
        (403, ErrorKind::Auth),
        (429, ErrorKind::Quota),
        (500, ErrorKind::Upstream),
    ] {
        let server = MockServer::start().await;
        let body = json!({ "error": { "message": format!("bad key {KEY}") } });
        Mock::given(path("/v1/organization/costs"))
            .respond_with(json_answer(status, &body))
            .mount(&server)
            .await;

        let error = read(&server, None).await.unwrap_err();

        assert_eq!(error.kind(), kind, "{status}");
        assert_eq!(error.status(), Some(status));
        assert!(!error.to_string().contains(KEY), "{error}");
    }
}

#[tokio::test]
async fn an_answer_that_is_not_a_page_is_an_invalid_response() {
    let server = MockServer::start().await;
    Mock::given(path("/v1/organization/costs"))
        .respond_with(json_answer(200, &json!({ "secret": KEY })))
        .mount(&server)
        .await;

    let error = read(&server, None).await.unwrap_err();

    assert_eq!(error.kind(), ErrorKind::InvalidResponse);
    assert!(!error.to_string().contains(KEY));
}

#[test]
fn transcription_is_told_from_the_line_item_or_the_model() {
    assert!(is_transcription(Some("gpt-transcribe, input"), None));
    assert!(is_transcription(Some("Audio transcriptions"), None));
    assert!(is_transcription(None, Some("whisper-1")));
    assert!(!is_transcription(Some("gpt-5.5 input"), Some("gpt-5.5")));
    assert!(!is_transcription(None, None));
}
