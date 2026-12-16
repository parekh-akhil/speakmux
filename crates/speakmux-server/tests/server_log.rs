//! The log of the running server, captured in memory: one line per request
//! and one per attempt, and nothing secret in any line or any answer. A
//! provider's own error text is logged only when `log_provider_messages`
//! is on, and then only on the attempt's line. The gateway's own reason for
//! refusing a target is always there.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;

use std::io;
use std::sync::{Arc, Mutex};

use reqwest::multipart::{Form, Part};
use serde_json::json;
use server_common::{KEY, KEY_VARIABLE, Running, client, env};
use speakmux_core::config::ChainKind;
use speakmux_core::routing::chain::ModelInfo;
use speakmux_core::routing::limits::Limits;
use speakmux_server::{ConfigFile, app, check};
use tracing::subscriber::DefaultGuard;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

const PROVIDER_VARIABLE: &str = "ZQ_LOCAL_KEY";
const PROVIDER_KEY: &str = "zq-provider-key-marker";
const PROVIDER_TEXT: &str = "zq-provider-text-marker";
const AUDIO: &str = "zq-audio-marker";
const SPOKEN: &str = "zq-text-marker";
const PROMPT: &str = "zq-prompt-marker";
const VOICE: &str = "zq-voice-marker";
const INSTRUCTIONS: &str = "zq-instructions-marker";
const HEADER: &str = "zq-header-marker";
const QUERY: &str = "zq-query-marker";
const SECRET_MODEL: &str = "sk-proj-ZQ7kLmarkerNoPqRsTuVwXyZ0123456789";
/// One whose letters and digits come only in short runs.
const SHORT_SECRET_MODEL: &str = "sk-ZQ.model-marker";

/// What a subscriber wrote, shared with the test.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl io::Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Captured {
    fn lines(&self) -> Vec<String> {
        let bytes = self.0.lock().unwrap().clone();
        String::from_utf8(bytes)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

/// A subscriber like the binary's, writing to memory for as long as the
/// guard lives. The tests run on one thread, so the server's tasks log
/// through it too.
fn capture() -> (Captured, DefaultGuard) {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .finish();
    (captured, tracing::subscriber::set_default(subscriber))
}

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
    let text = gateway_text(uri, settings);
    Running::start_with(&text, &env(&[(PROVIDER_VARIABLE, PROVIDER_KEY)])).await
}

/// The configuration of [`gateway`].
fn gateway_text(uri: &str, settings: &str) -> String {
    format!(
        "[server]\nlisten = \"127.0.0.1:0\"\n{settings}\n\n\
         [server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n[retry]\nenabled = false\n\n\
         [providers.local]\nkind = \"openai_compatible\"\nbase_url = \"{uri}/v1\"\n\
         credentials = [\"env:{PROVIDER_VARIABLE}\"]\nstt_models = [\"whisper\"]\n\
         tts_models = [\"voice-model\"]\n\n\
         [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.listen.steps]]\ntargets = [\"local/whisper\"]\n\n\
         [chains.speak]\nkind = \"tts\"\ndeadline_ms = 20000\n\n\
         [[chains.speak.steps]]\ntargets = [\"local/voice-model\"]\n"
    )
}

/// Everything a client saw of one answer: the status line, the headers and
/// the body.
async fn seen(response: reqwest::Response) -> String {
    let head = format!("{} {:?}", response.status(), response.headers());
    format!("{head}\n{}", response.text().await.unwrap())
}

/// A transcription, a speech request and two requests naming a model that may
/// be a key, each with markers in every place a client can put one.
async fn requests(gateway: &Running) -> Vec<String> {
    let http = client();
    let form = Form::new()
        .part(
            "file",
            Part::bytes(format!("RIFF{AUDIO}").into_bytes()).file_name("clip.wav"),
        )
        .text("model", "listen")
        .text("prompt", PROMPT);
    let transcription = http
        .post(gateway.url(&format!("/v1/audio/transcriptions?zq={QUERY}")))
        .header("authorization", format!("Bearer {KEY}"))
        .header("x-zq", HEADER)
        .multipart(form);
    let speech = |model: &str| {
        http.post(gateway.url(&format!("/v1/audio/speech?zq={QUERY}")))
            .header("authorization", format!("Bearer {KEY}"))
            .header("x-zq", HEADER)
            .json(&json!({ "model": model, "input": SPOKEN, "voice": VOICE,
                             "instructions": INSTRUCTIONS }))
    };
    let mut answers = Vec::new();
    for request in [
        transcription,
        speech("speak"),
        speech(SECRET_MODEL),
        speech(SHORT_SECRET_MODEL),
    ] {
        answers.push(seen(request.send().await.unwrap()).await);
    }
    answers
}

/// What must never be in an answer or a log line.
fn secrets(provider: &MockServer) -> Vec<String> {
    let address = provider.address().to_string();
    [
        KEY,
        PROVIDER_KEY,
        AUDIO,
        SPOKEN,
        PROMPT,
        VOICE,
        INSTRUCTIONS,
        HEADER,
        QUERY,
        SECRET_MODEL,
        SHORT_SECRET_MODEL,
        "marker",
        address.as_str(),
    ]
    .iter()
    .map(|secret| (*secret).to_owned())
    .collect()
}

#[tokio::test]
async fn nothing_secret_is_in_an_answer_or_a_log_line() {
    let provider = failing().await;
    let gateway = gateway(&provider.uri(), "").await;
    let (captured, _guard) = capture();

    let answers = requests(&gateway).await;
    gateway.stop().await.unwrap();

    let lines = captured.lines();
    assert!(lines.len() >= 6, "{lines:#?}");
    for text in answers.iter().chain(&lines) {
        for secret in secrets(&provider).iter().chain([&PROVIDER_TEXT.to_owned()]) {
            assert!(!text.contains(secret.as_str()), "{secret} in {text}");
        }
    }
}

#[tokio::test]
async fn with_the_switch_on_the_providers_text_is_only_on_the_attempt_line() {
    let provider = failing().await;
    let gateway = gateway(&provider.uri(), "log_provider_messages = true").await;
    let (captured, _guard) = capture();

    let answers = requests(&gateway).await;
    gateway.stop().await.unwrap();

    for answer in &answers {
        assert!(!answer.contains(PROVIDER_TEXT), "{answer}");
    }
    let lines = captured.lines();
    let with_text: Vec<&String> = lines
        .iter()
        .filter(|line| line.contains(PROVIDER_TEXT))
        .collect();
    assert_eq!(with_text.len(), 2, "{lines:#?}");
    assert!(
        with_text
            .iter()
            .all(|line| line.contains("speakmux::attempt")),
        "{with_text:#?}"
    );
    let other_secrets = secrets(&provider);
    for line in &lines {
        let line = line.replace(PROVIDER_TEXT, "");
        for secret in &other_secrets {
            assert!(!line.contains(secret.as_str()), "{secret} in {line}");
        }
    }
}

/// The gateway's own reason for refusing a target is fixed text and is on
/// the attempt's line whatever the switch says. It repeats nothing of the
/// request, and no provider is called.
#[tokio::test]
async fn a_refusal_of_the_gateway_is_logged_with_the_switch_off_and_on() {
    let provider = failing().await;
    let sentences = format!("{SPOKEN} one. {SPOKEN} two. {SPOKEN} three.");
    for switch in ["", "log_provider_messages = true"] {
        let text = format!(
            "[chunking]\nmax_pieces = 2\n\n{}",
            gateway_text(&provider.uri(), switch)
        );
        let limited = ModelInfo {
            id: "voice-model".to_owned(),
            kind: ChainKind::Tts,
            limits: Limits {
                max_chars: Some(25),
                ..Limits::default()
            },
        };
        let file = ConfigFile {
            text: &text,
            name: "config.toml",
        };
        let state = check(file, &env(&[(PROVIDER_VARIABLE, PROVIDER_KEY)]))
            .unwrap()
            .with_providers(|providers| providers.with_model("local", limited))
            .ready()
            .await
            .unwrap();
        let gateway = Running::serve(&state, app(state.clone())).await;
        let (captured, _guard) = capture();

        let request = client()
            .post(gateway.url("/v1/audio/speech"))
            .header("authorization", format!("Bearer {KEY}"))
            .json(&json!({ "model": "speak", "input": sentences, "voice": VOICE }));
        assert_eq!(request.send().await.unwrap().status().as_u16(), 413);
        gateway.stop().await.unwrap();

        let lines = captured.lines();
        let attempts: Vec<&String> = lines
            .iter()
            .filter(|line| line.contains("speakmux::attempt:"))
            .collect();
        assert_eq!(attempts.len(), 1, "{lines:#?}");
        let refusal = "refusal=\"the text would need more pieces at this target's `max_chars` \
                       than `max_pieces` of `[chunking]` allows\"";
        assert!(attempts[0].contains(refusal), "{}", attempts[0]);
        assert!(!attempts[0].contains("provider_message"), "{}", attempts[0]);
        for line in &lines {
            for secret in secrets(&provider) {
                assert!(!line.contains(&secret), "{secret} in {line}");
            }
        }
    }
    assert!(provider.received_requests().await.unwrap().is_empty());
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
        let request = client()
            .get(gateway.url(path))
            .header("authorization", format!("Bearer {KEY}"));
        answers.push(seen(request.send().await.unwrap()).await);
    }
    let without_key = client().get(gateway.url("/zq-path-marker")).send().await;
    answers.push(seen(without_key.unwrap()).await);
    for path in ["/v1/models/zq-path-marker", "/v1/audio/voices?model=listen"] {
        let request = client()
            .get(gateway.url(path))
            .header("authorization", format!("Bearer {KEY}"));
        request.send().await.unwrap();
    }
    let wrong_method = client()
        .get(gateway.url("/v1/audio/speech"))
        .header("authorization", format!("Bearer {KEY}"));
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

/// One line per request, with its method, path, status, latency, model and
/// number of attempts; one line per attempt, with its target, code,
/// latency and the provider's status. A model that may be a key is written
/// as a placeholder.
#[tokio::test]
async fn each_request_and_each_attempt_has_its_line() {
    let provider = failing().await;
    let gateway = gateway(&provider.uri(), "").await;
    let (captured, _guard) = capture();

    requests(&gateway).await;
    gateway.stop().await.unwrap();

    let lines = captured.lines();
    let of = |target: &str| -> Vec<&String> {
        lines.iter().filter(|line| line.contains(target)).collect()
    };
    let requests = of("speakmux::request:");
    let attempts = of("speakmux::attempt:");
    assert_eq!((requests.len(), attempts.len()), (4, 2), "{lines:#?}");
    let first = requests[0];
    for part in [
        " INFO ",
        "method=POST",
        "path=/v1/audio/transcriptions",
        "status=502",
        "latency_ms=",
        "model=\"listen\"",
        "attempts=1",
    ] {
        assert!(first.contains(part), "{part} in {first}");
    }
    assert!(requests[1].contains("model=\"speak\""), "{}", requests[1]);
    for hidden in &requests[2..] {
        assert!(hidden.contains("status=404"), "{hidden}");
        assert!(hidden.contains("model=\"(model not shown)\""), "{hidden}");
        assert!(hidden.contains("attempts=0"), "{hidden}");
    }
    let attempt = attempts[0];
    for part in [
        "tried=\"local/whisper\"",
        "code=\"provider_error\"",
        "latency_ms=",
        "provider_status=500",
    ] {
        assert!(attempt.contains(part), "{part} in {attempt}");
    }
    assert!(!attempt.contains("provider_message"), "{attempt}");
    assert!(attempts[1].contains("tried=\"local/voice-model\""));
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
