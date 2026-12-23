//! OpenAI through the whole gateway: an `openai` entry whose adapter talks to
//! a local server instead of OpenAI, beside a `groq` entry whose server
//! answers as Groq answers a wrong key. A client calls the gateway over
//! HTTP.
//!
//! No answer of OpenAI has been recorded yet, so the local server's answers
//! are written by hand from the shapes of OpenAI's API reference
//! (<https://developers.openai.com/api/reference/resources/audio/subresources/transcriptions/methods/create/>).
//! Nothing reaches the network and no real key is used. Every test captures
//! the log; `server_adapters` says why.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_adapters;
mod server_capture;
mod server_common;
mod server_replay;
mod server_speech;

use serde_json::{Value, json};
use server_adapters::{
    GROQ, OPENAI, answered, bytes_of, gateway, groq, groq_at, head, holds_none, openai_at,
    received_at, secrets, seen, sent_header, transcription,
};
use server_capture::capture;
use server_common::{Running, env, error_answer};
use server_replay::{TRANSCRIPTIONS, post};
use speakmux_server::{ConfigFile, ServeError, check};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const WHISPER: &str = "groq/whisper-large-v3";
const TRANSCRIBE: &str = "openai/gpt-transcribe";

/// The text of the hand-written transcription.
const HEARD: &str = "What is the weather in Mumbai today?";
const PROMPT: &str = "Priya Deshmukh, Ahmedabad";

/// A chain that tries Groq, then OpenAI.
fn config() -> String {
    format!(
        "{}[chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.listen.steps]]\ntargets = [\"{WHISPER}\", \"{TRANSCRIBE}\"]\n",
        head(&["groq", "openai"])
    )
}

/// A server that answers OpenAI's transcription endpoint as
/// `gpt-transcribe` answers: the text, the languages found and the seconds
/// billed.
async fn openai() -> MockServer {
    let server = MockServer::start().await;
    let body = json!({ "text": HEARD, "languages": [{ "code": "hi" }],
                       "usage": { "type": "duration", "seconds": 3 } });
    Mock::given(method("POST"))
        .and(path(TRANSCRIPTIONS))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body.to_string(), "application/json"))
        .mount(&server)
        .await;
    server
}

/// The gateway of [`config`] over `groq` and `openai`.
async fn start(groq: &MockServer, openai: &MockServer) -> Running {
    let served = vec![("groq", groq_at(groq)), ("openai", openai_at(openai))];
    gateway(&config(), served).await
}

/// The text fields of the multipart body of `request`, in order, without
/// the file.
fn fields(request: &Request) -> Vec<(String, String)> {
    let body = String::from_utf8_lossy(&request.body);
    let mut found = Vec::new();
    for part in body
        .split("Content-Disposition: form-data; name=\"")
        .skip(1)
    {
        let Some((name, rest)) = part.split_once('"') else {
            continue;
        };
        if rest.starts_with("; filename=") {
            continue;
        }
        let value = rest
            .split_once("\r\n\r\n")
            .map(|(_, value)| value.split("\r\n--").next().unwrap_or_default())
            .unwrap_or_default();
        found.push((name.to_owned(), value.to_owned()));
    }
    found
}

/// `expected` as owned pairs, to compare with [`fields`].
fn owned(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    let pairs = expected
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
    pairs.collect()
}

/// Groq rejects its key, so the chain falls back to OpenAI: the clip goes
/// with the language as a list of one and the prompt as it is, with
/// OpenAI's key as a bearer token.
#[tokio::test]
async fn the_chain_falls_back_from_groq_to_openai() {
    let (groq, openai) = (groq(false).await, openai().await);
    let (_log, _guard) = capture();
    let gateway = start(&groq, &openai).await;

    let form = transcription(
        "hi-weather.wav",
        &[("model", "listen"), ("language", "hi"), ("prompt", PROMPT)],
    );
    let heard = post(&gateway, form).await;

    answered(
        &heard,
        TRANSCRIBE,
        &format!("{WHISPER} provider_auth, {TRANSCRIBE} ok"),
    );
    assert_eq!(
        heard.json::<Value>().await.unwrap(),
        json!({ "text": HEARD })
    );
    let mut received = received_at(&openai, TRANSCRIPTIONS).await;
    assert_eq!(received.len(), 1);
    let listened = received.remove(0);
    assert_eq!(
        sent_header(&listened, "authorization"),
        format!("Bearer {}", OPENAI.1)
    );
    let expected = [
        ("model", "gpt-transcribe"),
        ("response_format", "json"),
        ("languages[]", "hi"),
        ("prompt", PROMPT),
    ];
    assert_eq!(fields(&listened), owned(&expected));
    let clip = bytes_of("hi-weather.wav");
    assert!(
        listened
            .body
            .windows(clip.len())
            .any(|window| window == clip.as_slice())
    );
    for request in groq.received_requests().await.unwrap() {
        assert_eq!(
            sent_header(&request, "authorization"),
            format!("Bearer {}", GROQ.1)
        );
    }
    gateway.stop().await.unwrap();
}

/// Segments and word timings are refused before any call to OpenAI.
#[tokio::test]
async fn timings_are_refused_before_a_call() {
    let (groq, openai) = (groq(false).await, openai().await);
    let (_log, _guard) = capture();
    let gateway = start(&groq, &openai).await;

    for timed in [
        &[("model", TRANSCRIBE), ("response_format", "verbose_json")][..],
        &[
            ("model", TRANSCRIBE),
            ("response_format", "verbose_json"),
            ("timestamp_granularities[]", "word"),
        ][..],
    ] {
        let timed = post(&gateway, transcription("en-weather.wav", timed)).await;
        error_answer(timed, 400, "unsupported_capability").await;
    }

    assert!(received_at(&openai, TRANSCRIPTIONS).await.is_empty());
    gateway.stop().await.unwrap();
}

/// OpenAI's error message, which can repeat the key and the prompt, never
/// reaches the client or the log.
#[tokio::test]
async fn nothing_of_openais_message_leaves_the_gateway() {
    let echoed = format!(
        "Incorrect API key provided: {} for Priya Deshmukh",
        OPENAI.1
    );
    let (groq, openai) = (groq(false).await, MockServer::start().await);
    let body = json!({ "error": { "message": echoed, "type": "invalid_request_error",
                                  "param": null, "code": "invalid_api_key" } });
    Mock::given(path(TRANSCRIPTIONS))
        .respond_with(ResponseTemplate::new(401).set_body_raw(body.to_string(), "application/json"))
        .mount(&openai)
        .await;
    let (log, _guard) = capture();
    let gateway = start(&groq, &openai).await;

    let form = transcription("en-names.wav", &[("model", "listen"), ("prompt", PROMPT)]);
    let heard = seen(post(&gateway, form).await).await;
    gateway.stop().await.unwrap();

    assert_eq!(heard.0, 502);
    assert!(heard.1.contains("provider_auth"), "{}", heard.1);
    let hidden = secrets(&[&groq, &openai], &["Deshmukh", "Ahmedabad", "Incorrect"]);
    holds_none(&heard.1, &hidden, "the answer to the transcription");
    let lines = log.lines();
    assert!(
        lines.iter().any(|line| line.contains(TRANSCRIBE)),
        "{lines:?}"
    );
    holds_none(&lines.join("\n"), &hidden, "the log");
}

/// A speech chain may not name OpenAI: the entry serves speech to text
/// only, so the gateway refuses to start, at the place of the target.
#[test]
fn a_speech_chain_cannot_name_openai() {
    let config = format!(
        "{}[chains.speak]\nkind = \"tts\"\ndeadline_ms = 20000\n\n\
         [[chains.speak.steps]]\ntargets = [\"openai/gpt-4o-mini-tts\"]\n",
        head(&["openai"])
    );
    let file = ConfigFile {
        text: &config,
        name: "config.toml",
    };

    let Err(ServeError::Refused { problems }) = check(file, &env(&[OPENAI])) else {
        panic!("a speech chain that names OpenAI was not refused");
    };

    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("config.toml:"), "{problems:?}");
    assert!(
        problems[0].contains("provider `openai` is of kind `openai`, which has no `tts` side"),
        "{problems:?}"
    );
}
