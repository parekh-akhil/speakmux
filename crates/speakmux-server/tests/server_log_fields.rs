//! The fields of a log line that a client chooses: a method HTTP does not
//! know, a path no route has and a chain name too long to be shown are not
//! written.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_capture;
mod server_common;

use serde_json::json;
use server_capture::capture;
use server_common::{KEY, KEY_VARIABLE, Running, client, env};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

const PROVIDER_VARIABLE: &str = "ZQ_LOCAL_KEY";
const PROVIDER_KEY: &str = "zq-provider-key-marker";
const PROVIDER_TEXT: &str = "zq-provider-text-marker";

/// A provider that fails every request with status 500 and its own text.
async fn failing() -> MockServer {
    let server = MockServer::start().await;
    let body = json!({ "error": { "message": PROVIDER_TEXT } });
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(500).set_body_json(body))
        .mount(&server)
        .await;
    server
}

/// A gateway over one `openai_compatible` entry at `uri`, with `settings`
/// in `[server]`, no retries, and a chain of each kind.
async fn gateway(uri: &str, settings: &str) -> Running {
    let text = format!(
        "[server]\nlisten = \"127.0.0.1:0\"\n{settings}\n\n\
         [server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n[retry]\nenabled = false\n\n\
         [providers.local]\nkind = \"openai_compatible\"\nbase_url = \"{uri}/v1\"\n\
         credentials = [\"env:{PROVIDER_VARIABLE}\"]\nstt_models = [\"whisper\"]\n\
         tts_models = [\"voice-model\"]\n\n\
         [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.listen.steps]]\ntargets = [\"local/whisper\"]\n\n\
         [chains.speak]\nkind = \"tts\"\ndeadline_ms = 20000\n\n\
         [[chains.speak.steps]]\ntargets = [\"local/voice-model\"]\n"
    );
    Running::start_with(&text, &env(&[(PROVIDER_VARIABLE, PROVIDER_KEY)])).await
}

/// Everything a client saw of one answer: the status line, the headers and
/// the body.
async fn seen(response: reqwest::Response) -> String {
    let head = format!("{} {:?}", response.status(), response.headers());
    format!("{head}\n{}", response.text().await.unwrap())
}

/// A `GET` of `path` with the gateway key.
fn get(gateway: &Running, path: &str) -> reqwest::RequestBuilder {
    client()
        .get(gateway.url(path))
        .header("authorization", format!("Bearer {KEY}"))
}

/// A method HTTP knows is written as it is; any other token may hold
/// anything a client put there, and is `(other)`.
#[tokio::test]
async fn a_method_http_does_not_know_is_not_written() {
    let provider = failing().await;
    let gateway = gateway(&provider.uri(), "").await;
    let (captured, _guard) = capture();
    let known = ["GET", "POST", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS"];

    for method in known.iter().chain(&["ZQ-METHOD-MARKER", "get", "TRACE"]) {
        let method = reqwest::Method::from_bytes(method.as_bytes()).unwrap();
        let request = client().request(method, gateway.url("/health"));
        request.send().await.unwrap();
    }
    gateway.stop().await.unwrap();

    let lines = captured.lines();
    let methods: Vec<&str> = lines
        .iter()
        .filter(|line| line.contains("speakmux::request:"))
        .map(|line| line.split_once("method=").unwrap().1)
        .map(|rest| rest.split_once(" path=").unwrap().0)
        .collect();
    assert_eq!(methods[..7], known);
    assert_eq!(methods[7..], ["(other)"; 3]);
    assert!(
        lines.iter().all(|line| !line.contains("MARKER")),
        "{lines:#?}"
    );
}

/// The path is written only for a route the server has: an unknown path may
/// hold anything a client put there, and is `(other)`.
#[tokio::test]
async fn a_path_no_route_has_is_not_written() {
    let provider = failing().await;
    let gateway = gateway(&provider.uri(), "").await;
    let (captured, _guard) = capture();

    let mut answers = Vec::new();
    for path in [
        "/health",
        "/v1/zq-path-marker",
        "/v1/audio/speech/zq-path-marker",
    ] {
        answers.push(seen(get(&gateway, path).send().await.unwrap()).await);
    }
    let without_key = client().get(gateway.url("/zq-path-marker")).send().await;
    answers.push(seen(without_key.unwrap()).await);
    for path in ["/v1/models/zq-path-marker", "/v1/audio/voices?model=listen"] {
        get(&gateway, path).send().await.unwrap();
    }
    let wrong_method = get(&gateway, "/v1/audio/speech");
    answers.push(seen(wrong_method.send().await.unwrap()).await);
    gateway.stop().await.unwrap();

    let lines = captured.lines();
    for text in answers.iter().chain(&lines) {
        assert!(!text.contains("marker"), "{text}");
    }
    let paths: Vec<&str> = lines
        .iter()
        .filter(|line| line.contains("speakmux::request:"))
        .map(|line| line.split_once("path=").unwrap().1)
        .map(|rest| rest.split_once(" status=").unwrap().0)
        .collect();
    assert_eq!(
        paths,
        [
            "/health",
            "(other)",
            "(other)",
            "(other)",
            "/v1/models/{model}",
            "/v1/audio/voices",
            "/v1/audio/speech"
        ]
    );
}

/// A chain is written by the rule for names, not the one for models: a name
/// with a long word is written, and one too long to be shown is not.
#[tokio::test]
async fn a_chain_is_logged_by_the_rule_for_names() {
    let provider = failing().await;
    let shown = "transcriptionwithoutseparators";
    let hidden = "zq-a-chain-name-of-more-than-32-characters";
    let chain = |name: &str| {
        format!(
            "[chains.{name}]\nkind = \"tts\"\ndeadline_ms = 20000\n\n\
             [[chains.{name}.steps]]\ntargets = [\"local/voice-model\"]\n\n"
        )
    };
    let text = format!(
        "[server]\nlisten = \"127.0.0.1:0\"\n\n[server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n\
         [retry]\nenabled = false\n\n[providers.local]\nkind = \"openai_compatible\"\n\
         base_url = \"{}/v1\"\ncredentials = [\"env:{PROVIDER_VARIABLE}\"]\n\
         tts_models = [\"voice-model\"]\n\n{}{}",
        provider.uri(),
        chain(shown),
        chain(hidden),
    );
    let gateway = Running::start_with(&text, &env(&[(PROVIDER_VARIABLE, PROVIDER_KEY)])).await;
    let (captured, _guard) = capture();

    for model in [shown, hidden] {
        let request = client()
            .post(gateway.url("/v1/audio/speech"))
            .header("authorization", format!("Bearer {KEY}"))
            .json(&json!({ "model": model, "input": "a", "voice": "b" }));
        assert_eq!(request.send().await.unwrap().status().as_u16(), 502);
    }
    gateway.stop().await.unwrap();

    let lines = captured.lines();
    let requests: Vec<&String> = lines
        .iter()
        .filter(|line| line.contains("speakmux::request:"))
        .collect();
    assert_eq!(requests.len(), 2, "{lines:#?}");
    assert!(
        requests[0].contains(&format!("model=\"{shown}\"")),
        "{}",
        requests[0]
    );
    assert!(
        requests[1].contains("model=\"(model not shown)\""),
        "{}",
        requests[1]
    );
}
