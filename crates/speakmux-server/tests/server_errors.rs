//! The error answers of requests a chain did not answer, through the
//! running server: when every failed call shared one code, the answer has
//! that code; failures that differ give `chain_exhausted`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use server_common::{KEY_VARIABLE, Running, env, error_answer};
use server_replay::{answer, form, header, post, recording};
use speakmux_core::config::Strategy;
use speakmux_core::routing::chain::Provider;
use speakmux_core::speech::{ErrorKind, ProviderError, SttProvider, SttRequest, Transcript};
use speakmux_server::{ConfigFile, app, check};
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
    let text = gateway_text(first, second, step_ms);
    Running::start_with(&text, &env(&[(VARIABLE, "zq-entry-key")])).await
}

/// The configuration of [`gateway`].
fn gateway_text(first: &MockServer, second: &MockServer, step_ms: u64) -> String {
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
    text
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

/// The OpenAI SDKs repeat a 502 unless the answer says not to: a rejected
/// key stays rejected, while any other failure may pass.
#[tokio::test]
async fn only_a_rejected_key_tells_the_client_not_to_retry() {
    let failures = [("error_auth", Some("false")), ("error_quota", None)];
    for (recording, expected) in failures {
        let (a, b) = (replayed(recording).await, replayed(recording).await);
        let gateway = gateway(&a, &b, 5_000).await;

        let response = post(&gateway, form(&[("model", "listen")])).await;

        let said = header(&response, "x-should-retry");
        assert_eq!(said.as_deref(), expected, "{recording}");
        gateway.stop().await.unwrap();
    }
}

/// The requests after the one that found every key rejected make no call,
/// and get the same answer: a client that repeats them would change
/// nothing.
#[tokio::test]
async fn a_request_that_finds_every_key_set_aside_as_rejected_gets_the_same_answer() {
    let (a, b) = (replayed("error_auth").await, replayed("error_auth").await);
    let gateway = gateway(&a, &b, 5_000).await;

    for attempts in ["a/m provider_auth, b/m provider_auth", ""] {
        let response = post(&gateway, form(&[("model", "listen")])).await;

        assert_eq!(
            header(&response, "x-speakmux-attempts").as_deref(),
            Some(attempts)
        );
        let said = header(&response, "x-should-retry");
        assert_eq!(said.as_deref(), Some("false"));
        assert_eq!(header(&response, "retry-after"), None);
        error_answer(response, 502, "provider_auth").await;
    }
    for provider in [&a, &b] {
        assert_eq!(provider.received_requests().await.unwrap().len(), 1);
    }
    gateway.stop().await.unwrap();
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

/// The status, the `Retry-After` header (when there is one) and the code
/// of a transcription through a gateway over `first` and `second`.
async fn retry_after(first: &MockServer, second: &MockServer) -> (u16, Option<String>, String) {
    let gateway = gateway(first, second, 5_000).await;
    let response = post(&gateway, form(&[("model", "listen")])).await;
    let status = response.status().as_u16();
    let wait = header(&response, "retry-after");
    let body: serde_json::Value = response.json().await.unwrap();
    gateway.stop().await.unwrap();
    (
        status,
        wait,
        body["error"]["code"].as_str().unwrap().to_owned(),
    )
}

/// Groq's recorded 429 asks for a wait of 2 s: the targets cool down for
/// that long, and the answer says when to come back, in whole seconds.
#[tokio::test]
async fn a_429_says_when_the_first_quota_cooldown_ends() {
    let (a, b) = (replayed("error_quota").await, replayed("error_quota").await);

    let (status, wait, _) = retry_after(&a, &b).await;

    assert_eq!((status, wait.as_deref()), (429, Some("2")));
}

#[tokio::test]
async fn a_503_says_when_the_first_quota_cooldown_ends() {
    let (a, b) = (replayed("error_quota").await, replayed("error_auth").await);

    let (status, wait, code) = retry_after(&a, &b).await;

    assert_eq!((status, code.as_str()), (503, "chain_exhausted"));
    assert_eq!(wait.as_deref(), Some("2"));
}

/// With no target cooling down for quota there is no time to give, and no
/// other status gets the header.
#[tokio::test]
async fn no_retry_after_without_a_quota_cooldown() {
    let failing = || ResponseTemplate::new(500);
    let (a, b) = (replayed("error_auth").await, provider(failing()).await);
    let (status, wait, _) = retry_after(&a, &b).await;
    assert_eq!((status, wait), (503, None));

    let (a, b) = (provider(failing()).await, provider(failing()).await);
    let (status, wait, _) = retry_after(&a, &b).await;
    assert_eq!((status, wait), (502, None));
}

/// A provider that fails every transcription with an error of its kind.
struct Failing(ErrorKind);

#[async_trait]
impl SttProvider for Failing {
    async fn transcribe(&self, _request: SttRequest) -> Result<Transcript, ProviderError> {
        Err(ProviderError::new(self.0, "zq-provider-text"))
    }
}

/// The answer of a gateway whose two targets both fail with `kind`: the
/// code is the one they share, and the field it is about is named.
async fn both_failing(kind: ErrorKind) -> serde_json::Value {
    let unused = MockServer::start().await;
    let text = gateway_text(&unused, &unused, 5_000);
    let file = ConfigFile {
        text: &text,
        name: "config.toml",
    };
    let failing = || Provider {
        stt: Some(Arc::new(Failing(kind)) as Arc<dyn SttProvider>),
        tts: None,
    };
    let state = check(file, &env(&[(VARIABLE, "zq-entry-key")]))
        .unwrap()
        .with_providers(|providers| {
            providers
                .with("a", Strategy::Ordered, vec![failing()])
                .with("b", Strategy::Ordered, vec![failing()])
        })
        .ready()
        .await
        .unwrap();
    let gateway = Running::serve(&state, app(state.clone())).await;
    let response = post(&gateway, form(&[("model", "listen")])).await;
    let status = response.status().as_u16();
    let body: serde_json::Value = response.json().await.unwrap();
    gateway.stop().await.unwrap();
    assert_eq!(status, 400, "{body}");
    body
}

#[tokio::test]
async fn every_target_refusing_the_language_is_400_unsupported_language() {
    let body = both_failing(ErrorKind::UnsupportedLanguage).await;

    assert_eq!(body["error"]["code"], "unsupported_language");
    assert_eq!(body["error"]["param"], "language");
}

#[tokio::test]
async fn every_target_lacking_a_capability_is_400_unsupported_capability() {
    let body = both_failing(ErrorKind::UnsupportedCapability).await;

    assert_eq!(body["error"]["code"], "unsupported_capability");
    assert_eq!(body["error"]["type"], "invalid_request_error");
}
