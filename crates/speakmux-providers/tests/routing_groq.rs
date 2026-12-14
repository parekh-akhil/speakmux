//! One request through the whole stack: the text of a configuration is
//! loaded, the registry builds the adapters, a chain is built over them and
//! routes a request to local servers that give Groq's recorded answers.
//!
//! Everything is the real thing except the network. A `groq` entry has a
//! fixed address, so the entries here are `openai_compatible` entries with a
//! `base_url`: the adapter Groq itself is built on.
//!
//! The clock is the real one, because a call goes over a real socket. No
//! test waits: no failure here is retried, and a cooldown is read at an
//! instant the test takes, never waited for.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use bytes::Bytes;
use speakmux_core::config::{Config, load};
use speakmux_core::routing::chain::Chain;
use speakmux_core::routing::health::{Cause, State};
use speakmux_core::routing::target::TargetId;
use speakmux_core::routing::time::FixedJitter;
use speakmux_core::routing::trace::Attempt;
use speakmux_core::speech::{AudioFormat, AudioInput, SttDetail, SttRequest, TtsRequest};
use speakmux_core::testkit::{self, Recording};
use speakmux_providers::registry;
use tokio::time::Instant;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

/// The whole of a computed wait, and never an exploring request.
const FULL: FixedJitter = FixedJitter(1.0);

const TRANSCRIPTIONS: &str = "/v1/audio/transcriptions";
const SPEECH: &str = "/v1/audio/speech";

/// One of Groq's committed recordings.
/// `text` with authentication off, which the default `listen` allows: the
/// gateway's own keys play no part here.
fn open(text: &str) -> String {
    format!("{text}\n[server.auth]\nenabled = false\n")
}

fn recording(name: &str) -> Recording {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/groq/recordings");
    testkit::load(&dir, name).unwrap()
}

/// The answer a server gives for `recording`: its status, headers and body.
fn answer(recording: &Recording) -> ResponseTemplate {
    let template = ResponseTemplate::new(recording.status);
    let with_headers = recording
        .headers
        .iter()
        .fold(template, |template, (name, value)| {
            template.insert_header(name.as_str(), value.as_str())
        });
    with_headers.set_body_bytes(recording.body.to_vec())
}

/// Matches a request with exactly one `authorization` header, whose value
/// is `Bearer` and `key`.
fn key_is(key: &'static str) -> impl Fn(&Request) -> bool {
    move |request: &Request| {
        let sent: Vec<&[u8]> = request
            .headers
            .get_all("authorization")
            .iter()
            .map(|value| value.as_bytes())
            .collect();
        sent == [format!("Bearer {key}").as_bytes()]
    }
}

/// Matches a multipart request whose `model` field is exactly `model`.
fn form_model_is(model: &'static str) -> impl Fn(&Request) -> bool {
    let field = format!("name=\"model\"\r\n\r\n{model}\r\n");
    move |request: &Request| {
        request
            .body
            .windows(field.len())
            .any(|window| window == field.as_bytes())
    }
}

/// The `model` of a JSON request body.
fn json_model(request: &Request) -> Option<String> {
    let body: serde_json::Value = serde_json::from_slice(&request.body).ok()?;
    Some(body.get("model")?.as_str()?.to_owned())
}

/// A server that gives `recording` to a transcription request for `model`
/// sent with `key`, and status 404 to anything else.
async fn transcribing(recording: &str, model: &'static str, key: &'static str) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(TRANSCRIPTIONS))
        .and(key_is(key))
        .and(form_model_is(model))
        .respond_with(answer(&self::recording(recording)))
        .mount(&server)
        .await;
    server
}

/// How many requests `server` received, matched or not.
async fn received(server: &MockServer) -> usize {
    server.received_requests().await.unwrap().len()
}

/// The clip `en-weather.wav` from `testdata/audio/` at the repository root.
fn clip() -> AudioInput {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/audio");
    AudioInput {
        bytes: Bytes::from(std::fs::read(path.join("en-weather.wav")).unwrap()),
        format: AudioFormat::Wav,
    }
}

fn stt_request() -> SttRequest {
    SttRequest {
        model: "the-model-of-the-request".to_owned(),
        audio: clip(),
        language: None,
        prompt: None,
        detail: SttDetail::Text,
    }
}

fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

/// The chain `name` of `config`, over the providers the registry builds
/// with the secrets of `env`.
fn chain(config: &Config, name: &str, env: &BTreeMap<String, String>) -> Chain {
    let providers = registry::targets(config, env).unwrap().providers();
    Chain::from_config(config, name, &providers).unwrap()
}

fn id(provider: &str, credential: usize, model: &str) -> TargetId {
    TargetId {
        provider: provider.to_owned(),
        credential,
        model: model.to_owned(),
    }
}

/// The trace as pairs of the printed target and the code of its outcome,
/// `ok` for a success.
fn outcomes(attempts: &[Attempt]) -> Vec<(String, &'static str)> {
    let outcome = |attempt: &Attempt| {
        let code = attempt.outcome.err().unwrap_or("ok");
        (attempt.target.to_string(), code)
    };
    attempts.iter().map(outcome).collect()
}

const MODEL: &str = "whisper-large-v3-turbo";
const OTHER_MODEL: &str = "whisper-large-v3";

/// A first target whose key the provider rejects and a second that answers:
/// the request falls back, the rejected key is set aside for every model,
/// and the next request does not call it.
#[tokio::test]
async fn a_rejected_key_falls_back_and_is_skipped_by_the_next_request() {
    let rejecting = transcribing("error_auth", MODEL, "zq-key-rejected").await;
    let working = transcribing("stt_sync", MODEL, "zq-key-working").await;
    let text = format!(
        "[providers.first]\nkind = \"openai_compatible\"\nbase_url = \"{}/v1\"\n\
         credentials = [\"env:KEY_FIRST\"]\n\n\
         [providers.second]\nkind = \"openai_compatible\"\nbase_url = \"{}/v1\"\n\
         credentials = [\"env:KEY_SECOND\"]\n\n\
         [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.listen.steps]]\ntargets = [\"first/{MODEL}\", \"second/{MODEL}\"]\n\n\
         [[chains.listen.steps]]\ntargets = [\"first/{OTHER_MODEL}\"]\n",
        rejecting.uri(),
        working.uri()
    );
    let config = load(&open(&text), "config.toml").unwrap();
    let secrets = env(&[
        ("KEY_FIRST", "zq-key-rejected"),
        ("KEY_SECOND", "zq-key-working"),
    ]);
    let chain = chain(&config, "listen", &secrets);
    let (first, second) = (id("first", 0, MODEL), id("second", 0, MODEL));
    let before = Instant::now();

    let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

    assert_eq!(
        routed.value.text.trim(),
        "What is the weather in Mumbai today?"
    );
    assert_eq!(routed.target, second);
    assert_eq!(
        outcomes(&routed.attempts),
        [
            (format!("first/{MODEL}"), "provider_auth"),
            (format!("second/{MODEL}"), "ok")
        ]
    );

    // The key is set aside as rejected, for the configured time.
    let after = Instant::now();
    let auth_cooldown = config.effective("listen").unwrap().health.auth_cooldown();
    let State::CoolingDown { until, cause } = chain.state(&first, after) else {
        panic!("the rejected key is not cooling down");
    };
    assert_eq!(cause, Cause::Auth);
    assert!(before + auth_cooldown <= until && until <= after + auth_cooldown);
    // A rejected key is rejected whatever the model: the target of the
    // second step, which was never called, is set aside with it.
    assert_eq!(
        chain.state(&id("first", 0, OTHER_MODEL), after),
        State::CoolingDown { until, cause }
    );
    assert_eq!(chain.state(&second, after), State::Available);

    // The next request skips the rejected key and makes one call.
    let next = chain.transcribe(stt_request(), &FULL).await.unwrap();
    assert_eq!(
        outcomes(&next.attempts),
        [(format!("second/{MODEL}"), "ok")]
    );

    // One request to the first server and two to the second, and nothing
    // that a server did not expect: each one had the key and the model of
    // its target, not the model of the request.
    assert_eq!(
        (received(&rejecting).await, received(&working).await),
        (1, 2)
    );
    let debug = format!("{chain:?} {routed:?}");
    assert!(!debug.contains("zq-key"), "{debug}");
}

/// Text to speech through a chain: the recorded WAV comes back byte for
/// byte, and the request carries the model of the target.
#[tokio::test]
async fn a_text_to_speech_chain_returns_the_recorded_audio() {
    let spoken = recording("tts_synthesis");
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(SPEECH))
        .and(key_is("zq-key-speaker"))
        .respond_with(answer(&spoken))
        .mount(&server)
        .await;
    let text = format!(
        "[providers.speaker]\nkind = \"openai_compatible\"\nbase_url = \"{}/v1\"\n\
         credentials = [\"env:KEY_SPEAKER\"]\n\n\
         [chains.speak]\nkind = \"tts\"\ndeadline_ms = 20000\n\n\
         [[chains.speak.steps]]\ntargets = [\"speaker/canopylabs/orpheus-v1-english\"]\n",
        server.uri()
    );
    let config = load(&open(&text), "config.toml").unwrap();
    let chain = chain(&config, "speak", &env(&[("KEY_SPEAKER", "zq-key-speaker")]));
    let request = TtsRequest {
        model: "the-model-of-the-request".to_owned(),
        input: "What is the weather in Mumbai today?".to_owned(),
        voice: "troy".to_owned(),
        language: None,
        format: AudioFormat::Wav,
        speed: None,
    };

    let routed = chain.synthesize(request, &FULL).await.unwrap();

    assert_eq!(routed.value.format, AudioFormat::Wav);
    assert_eq!(routed.value.audio, spoken.body);
    assert_eq!(&routed.value.audio[..4], b"RIFF");
    // The target splits at the first `/`: the rest is the model.
    let model = "canopylabs/orpheus-v1-english";
    assert_eq!(routed.target, id("speaker", 0, model));
    assert_eq!(
        outcomes(&routed.attempts),
        [(format!("speaker/{model}"), "ok")]
    );
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(json_model(&requests[0]).as_deref(), Some(model));

    // A speech-to-text request to this chain is refused before any call.
    let wrong = chain.transcribe(stt_request(), &FULL).await.unwrap_err();
    assert_eq!(wrong.code(), "chain_kind_mismatch");
    assert_eq!(received(&server).await, 1);
}

/// A step that spreads over two models with `round_robin`, of an entry that
/// spreads over its two keys with `round_robin`: four requests reach each
/// pair of model and key once.
#[tokio::test]
async fn round_robin_over_two_keys_of_one_entry_sends_both_keys() {
    let heard = answer(&recording("stt_sync"));
    let server = MockServer::start().await;
    let pairs = [
        (MODEL, "zq-key-one"),
        (MODEL, "zq-key-two"),
        (OTHER_MODEL, "zq-key-one"),
        (OTHER_MODEL, "zq-key-two"),
    ];
    for (model, key) in pairs {
        Mock::given(method("POST"))
            .and(path(TRANSCRIPTIONS))
            .and(key_is(key))
            .and(form_model_is(model))
            .respond_with(heard.clone())
            .expect(1)
            .mount(&server)
            .await;
    }
    let text = format!(
        "[providers.pool]\nkind = \"openai_compatible\"\nbase_url = \"{}/v1\"\n\
         credentials = [\"env:KEY_ONE\", \"env:KEY_TWO\"]\nstrategy = \"round_robin\"\n\n\
         [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.listen.steps]]\ntargets = [\"pool/{MODEL}\", \"pool/{OTHER_MODEL}\"]\n\
         strategy = \"round_robin\"\n",
        server.uri()
    );
    let config = load(&open(&text), "config.toml").unwrap();
    let secrets = env(&[("KEY_ONE", "zq-key-one"), ("KEY_TWO", "zq-key-two")]);
    let chain = chain(&config, "listen", &secrets);

    let mut answered = Vec::new();
    for _ in 0..4 {
        let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();
        assert_eq!(routed.attempts.len(), 1);
        answered.push(routed.target.to_string());
    }

    // `#2` is the second key of the entry's list.
    assert_eq!(
        answered,
        [
            format!("pool/{MODEL}"),
            format!("pool/{OTHER_MODEL}"),
            format!("pool/{MODEL}#2"),
            format!("pool/{OTHER_MODEL}#2"),
        ]
    );
    // Each pair of model and key got exactly one request, and the server
    // got no other.
    server.verify().await;
    assert_eq!(received(&server).await, 4);
}

/// A first entry that does not know its model, with the answer Groq gave
/// for a model that does not exist (status 404), and a second that answers:
/// the request falls back, and the first target is not set aside.
#[tokio::test]
async fn a_model_the_first_provider_does_not_know_falls_back_to_the_second() {
    const RETIRED: &str = "speakmux-no-such-model";
    let not_found = recording("error_bad_request");
    assert_eq!(not_found.status, 404);
    let unknowing = transcribing("error_bad_request", RETIRED, "zq-key-first").await;
    let working = transcribing("stt_sync", MODEL, "zq-key-backup").await;
    let text = format!(
        "[providers.first]\nkind = \"openai_compatible\"\nbase_url = \"{}/v1\"\n\
         credentials = [\"env:KEY_FIRST\"]\n\n\
         [providers.backup]\nkind = \"openai_compatible\"\nbase_url = \"{}/v1\"\n\
         credentials = [\"env:KEY_BACKUP\"]\n\n\
         [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.listen.steps]]\ntargets = [\"first/{RETIRED}\", \"backup/{MODEL}\"]\n",
        unknowing.uri(),
        working.uri()
    );
    let config = load(&open(&text), "config.toml").unwrap();
    let secrets = env(&[
        ("KEY_FIRST", "zq-key-first"),
        ("KEY_BACKUP", "zq-key-backup"),
    ]);
    let chain = chain(&config, "listen", &secrets);

    for _ in 0..2 {
        let routed = chain.transcribe(stt_request(), &FULL).await.unwrap();

        assert_eq!(
            routed.value.text.trim(),
            "What is the weather in Mumbai today?"
        );
        assert_eq!(routed.target, id("backup", 0, MODEL));
        assert_eq!(
            outcomes(&routed.attempts),
            [
                (format!("first/{RETIRED}"), "invalid_request"),
                (format!("backup/{MODEL}"), "ok")
            ]
        );
        // The error says nothing of the key or of how well the provider
        // works: the target is called again by the next request.
        assert_eq!(
            chain.state(&id("first", 0, RETIRED), Instant::now()),
            State::Available
        );
    }
    assert_eq!(
        (received(&unknowing).await, received(&working).await),
        (2, 2)
    );
}
