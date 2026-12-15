//! The error answers of requests a chain did not answer, through the
//! running server: when every failed call shared one code, the answer has
//! that code; failures that differ give `chain_exhausted`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;

use std::time::Duration;

use server_common::{KEY_VARIABLE, Running, env, error_answer};
use server_replay::{answer, form, header, post, recording};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

const VARIABLE: &str = "ZQ_ENTRY_KEY";

/// A provider that answers every request with `template`.
async fn provider(template: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(template)
        .mount(&server)
        .await;
    server
}

/// A provider that replays Groq's recording `name`.
async fn replayed(name: &str) -> MockServer {
    provider(answer(&recording(name))).await
}

/// A gateway with an `openai_compatible` entry `a` at `first` and `b` at
/// `second`, no retries, and a chain `listen` with one step for each, each
/// step given `step_ms`.
async fn gateway(first: &MockServer, second: &MockServer, step_ms: u64) -> Running {
    let entry = |name: &str, uri: &str| {
        format!(
            "[providers.{name}]\nkind = \"openai_compatible\"\nbase_url = \"{uri}/v1\"\n\
             credentials = [\"env:{VARIABLE}\"]\nstt_models = [\"m\"]\n\n"
        )
    };
    let text = format!(
        "[server]\nlisten = \"127.0.0.1:0\"\n\n[server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n\
         [retry]\nenabled = false\n\n{}{}\
         [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.listen.steps]]\ntargets = [\"a/m\"]\ndeadline_ms = {step_ms}\n\n\
         [[chains.listen.steps]]\ntargets = [\"b/m\"]\ndeadline_ms = {step_ms}\n",
        entry("a", &first.uri()),
        entry("b", &second.uri()),
    );
    Running::start_with(&text, &env(&[(VARIABLE, "zq-entry-key")])).await
}

/// The answer to a transcription through a gateway over `first` and
/// `second`: its status, its code and its attempts header.
async fn answered(first: &MockServer, second: &MockServer, step_ms: u64) -> (u16, String, String) {
    let gateway = gateway(first, second, step_ms).await;
    let response = post(&gateway, form(&[("model", "listen")])).await;
    let status = response.status().as_u16();
    let attempts = header(&response, "x-speakmux-attempts").unwrap();
    let body: serde_json::Value = response.json().await.unwrap();
    gateway.stop().await.unwrap();
    let code = body["error"]["code"].as_str().unwrap().to_owned();
    (status, code, attempts)
}

#[tokio::test]
async fn every_target_out_of_quota_is_429_provider_quota() {
    let (a, b) = (replayed("error_quota").await, replayed("error_quota").await);

    let (status, code, attempts) = answered(&a, &b, 5_000).await;

    assert_eq!((status, code.as_str()), (429, "provider_quota"));
    assert_eq!(attempts, "a/m provider_quota, b/m provider_quota");
}

#[tokio::test]
async fn every_key_rejected_is_502_provider_auth() {
    let (a, b) = (replayed("error_auth").await, replayed("error_auth").await);

    let (status, code, _) = answered(&a, &b, 5_000).await;

    assert_eq!((status, code.as_str()), (502, "provider_auth"));
}

#[tokio::test]
async fn every_target_failing_is_502_provider_error() {
    let (a, b) = (
        provider(ResponseTemplate::new(500)).await,
        provider(ResponseTemplate::new(503)).await,
    );

    let (status, code, _) = answered(&a, &b, 5_000).await;

    assert_eq!((status, code.as_str()), (502, "provider_error"));
}

/// Each step's time runs out while the chain's does not: every call is cut,
/// which counts as `provider_timeout`.
#[tokio::test]
async fn every_target_too_slow_is_504_provider_timeout() {
    let slow = || ResponseTemplate::new(200).set_delay(Duration::from_secs(5));
    let (a, b) = (provider(slow()).await, provider(slow()).await);

    let (status, code, attempts) = answered(&a, &b, 200).await;

    assert_eq!((status, code.as_str()), (504, "provider_timeout"));
    assert_eq!(attempts, "a/m provider_timeout, b/m provider_timeout");
}

#[tokio::test]
async fn failures_that_differ_are_503_chain_exhausted() {
    let (a, b) = (replayed("error_quota").await, replayed("error_auth").await);

    let (status, code, attempts) = answered(&a, &b, 5_000).await;

    assert_eq!((status, code.as_str()), (503, "chain_exhausted"));
    assert_eq!(attempts, "a/m provider_quota, b/m provider_auth");
}

/// The shape of such an answer: the fixed message of its code.
#[tokio::test]
async fn the_answer_is_in_the_openai_shape_with_the_codes_fixed_message() {
    let (a, b) = (replayed("error_quota").await, replayed("error_quota").await);
    let gateway = gateway(&a, &b, 5_000).await;

    let response = post(&gateway, form(&[("model", "listen")])).await;

    let body = error_answer(response, 429, "provider_quota").await;
    assert_eq!(body["error"]["type"], "rate_limit_error");
    assert_eq!(
        body["error"]["message"],
        "the provider's quota or rate limit was reached"
    );
    gateway.stop().await.unwrap();
}
