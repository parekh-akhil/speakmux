//! Streamed speech through a gateway on a real port: both forms, breaks,
//! clients that leave or read slowly, and the row the usage log keeps.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;
mod server_speech;

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use reqwest::Response;
use serde_json::{Value, json};
use server_common::{KEY_VARIABLE, Running, browser, env, error_answer};
use server_speech::say;
use speakmux_core::config::Strategy;
use speakmux_core::routing::chain::Provider;
use speakmux_core::speech::{
    ErrorKind, ProviderError, SttProvider, SttRequest, Tokens, Transcript,
};
use speakmux_core::testkit::{Beat, ScriptedSpeech};
use speakmux_server::admin::Admin;
use speakmux_server::{ConfigFile, app, check};

const PASSWORD: &str = "correct horse battery staple";
const VARIABLE: &str = "ZQ_DEEPGRAM_KEY";

/// The model whose limit, 2000 characters, is in Deepgram's manifest.
const MODEL: &str = "aura-2";

/// The side of a Deepgram entry these tests do not use.
struct Deaf;

#[async_trait]
impl SttProvider for Deaf {
    async fn transcribe(&self, _request: SttRequest) -> Result<Transcript, ProviderError> {
        Err(ProviderError::new(ErrorKind::InvalidRequest, "deaf"))
    }
}

/// A gateway with the chain `speak` over the entries `first` and `second`,
/// of the kind `deepgram`, each played by a script, and `extra`.
struct Gateway {
    server: Running,
    browser: reqwest::Client,
    _folder: tempfile::TempDir,
}

impl Gateway {
    async fn start(first: &Arc<ScriptedSpeech>, second: &Arc<ScriptedSpeech>, extra: &str) -> Self {
        let text = format!(
            "[server]\nlisten = \"127.0.0.1:0\"\nmax_request_bytes = 1048576\n\n\
             [server.auth]\nkeys = [\"env:{KEY_VARIABLE}\"]\n\n[retry]\nenabled = false\n\n\
             [providers.first]\nkind = \"deepgram\"\ncredentials = [\"env:{VARIABLE}\"]\n\n\
             [providers.second]\nkind = \"deepgram\"\ncredentials = [\"env:{VARIABLE}\"]\n\n\
             [chains.speak]\nkind = \"tts\"\ndeadline_ms = 20000\n\n\
             [[chains.speak.steps]]\ntargets = [\"first/{MODEL}\"]\ndeadline_ms = 2000\n\n\
             [[chains.speak.steps]]\ntargets = [\"second/{MODEL}\"]\n\n{extra}"
        );
        let folder = tempfile::tempdir().unwrap();
        let store = speakmux_store::Store::open(&folder.path().join("speakmux.db")).unwrap();
        let opened = Admin::open(store, false, None).unwrap();
        let code = opened.setup_code.clone().unwrap();
        let file = ConfigFile {
            text: &text,
            name: "config.toml",
        };
        let played = |script: &Arc<ScriptedSpeech>| Provider {
            stt: Some(Arc::new(Deaf)),
            tts: Some(script.clone()),
        };
        let state = check(file, &env(&[(VARIABLE, "zq-deepgram-key")]))
            .unwrap()
            .with_providers(|providers| {
                providers
                    .with("first", Strategy::Ordered, vec![played(first)])
                    .with("second", Strategy::Ordered, vec![played(second)])
            })
            .with_admin(opened.admin)
            .ready()
            .await
            .unwrap();
        let server = Running::serve(&state, app(state.clone())).await;
        let browser = browser();
        let answer = browser
            .post(server.url("/admin/api/setup"))
            .json(&json!({ "code": code, "password": PASSWORD }))
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), 204);
        Self {
            server,
            browser,
            _folder: folder,
        }
    }

    /// One whose `first` plays `script`; `second` must not be called.
    async fn of(script: ScriptedSpeech) -> (Self, Arc<ScriptedSpeech>) {
        let script = Arc::new(script);
        let gateway = Self::start(&script, &Arc::new(ScriptedSpeech::new([])), "").await;
        (gateway, script)
    }

    /// Asks `speak` for "Hello." in `form` as `format`.
    async fn ask(&self, form: &str, format: &str) -> Response {
        say(&self.server, &asking(form, format, "Hello.")).await
    }

    /// The newest row of the usage log, once it has one, with its attempts.
    async fn row(&self) -> (Value, Vec<Value>) {
        for _ in 0..100 {
            let page = self.read("/activity").await;
            if let Some(item) = page["items"].as_array().unwrap().first() {
                let detail = self.read(&format!("/activity/{}", item["id"])).await;
                return (item.clone(), detail["attempts"].as_array().unwrap().clone());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the usage log kept no request");
    }

    async fn read(&self, path: &str) -> Value {
        let url = self.server.url(&format!("/admin/api{path}"));
        self.browser
            .get(url)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    }
}

fn asking(form: &str, format: &str, text: &str) -> Value {
    json!({
        "model": "speak", "input": text, "voice": "aura-2-thalia-en",
        "response_format": format, "stream_format": form,
    })
}

fn header<'a>(response: &'a Response, name: &str) -> &'a str {
    response.headers()[name].to_str().unwrap()
}

/// All of the body, and whether it came to its end.
async fn body(mut response: Response) -> (Vec<u8>, bool) {
    let mut body = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(piece)) => body.extend_from_slice(&piece),
            Ok(None) => return (body, true),
            Err(_) => return (body, false),
        }
    }
}

/// The events of a body: each `data: ` line, read as JSON.
fn events(body: &[u8]) -> Vec<Value> {
    let text = std::str::from_utf8(body).unwrap();
    text.split_terminator("\n\n")
        .map(|event| serde_json::from_str(event.strip_prefix("data: ").unwrap()).unwrap())
        .collect()
}

/// Waits until `script` has no call under way.
async fn ended(script: &ScriptedSpeech) {
    let began = Instant::now();
    while script.open() > 0 {
        assert!(began.elapsed() < Duration::from_secs(5), "still open");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn audio_arrives_before_the_provider_has_finished() {
    let (gateway, _) = Gateway::of(ScriptedSpeech::new([vec![
        Beat::audio(b"aabb"),
        Beat::wait(700),
        Beat::audio(b"ccdd"),
    ]]))
    .await;
    let asked = Instant::now();

    let mut response = gateway.ask("audio", "pcm").await;
    let first = response.chunk().await.unwrap().unwrap();

    assert!(asked.elapsed() < Duration::from_millis(600));
    assert_eq!(first, "aabb");
    assert_eq!(response.status(), 200);
    assert_eq!(header(&response, "content-type"), "audio/pcm");
    assert_eq!(header(&response, "x-speakmux-streamed"), "provider");
    assert_eq!(header(&response, "x-speakmux-provider"), "first");
    assert_eq!(header(&response, "x-speakmux-model"), MODEL);
    assert_eq!(
        header(&response, "x-speakmux-attempts"),
        format!("first/{MODEL} ok")
    );
    assert!(response.headers().get("content-length").is_none());
    assert_eq!(body(response).await, (b"ccdd".to_vec(), true));
    let (row, attempts) = gateway.row().await;
    assert_eq!(row["outcome"], "ok");
    assert_eq!(row["status"], 200);
    assert_eq!(row["streamed"], "provider");
    assert_eq!(row["characters"], 6);
    assert_eq!(row["service"], "first");
    assert!(row["cost_usd"].as_f64().unwrap() > 0.0);
    assert!(row["first_ms"].as_u64().unwrap() < 600, "{row}");
    assert!(row["latency_ms"].as_u64().unwrap() >= 650, "{row}");
    assert_eq!(attempts.len(), 1);
}

#[tokio::test]
async fn a_wav_stream_has_one_header_of_unknown_length() {
    let (gateway, _) = Gateway::of(ScriptedSpeech::new([vec![Beat::Audio(
        server_speech_wav(b"aabb").into(),
    )]]))
    .await;

    let (audio, whole) = body(gateway.ask("audio", "wav").await).await;

    assert!(whole);
    assert_eq!(audio[..4], *b"RIFF");
    assert_eq!(audio[4..8], [0xFF; 4]);
    assert_eq!(audio[40..44], [0xFF; 4]);
    assert_eq!(audio[44..], *b"aabb");
    let (row, _) = gateway.row().await;
    let seconds = row["audio_seconds"].as_f64().unwrap();
    assert!((seconds - 2.0 / 24_000.0).abs() < 1e-9, "{row}");
}

/// A mono 16-bit WAV file at 24000 Hz.
fn server_speech_wav(samples: &[u8]) -> Vec<u8> {
    let length = u32::try_from(samples.len()).unwrap();
    let mut file = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    file.extend_from_slice(&24_000_u32.to_le_bytes());
    file.extend_from_slice(&48_000_u32.to_le_bytes());
    file.extend_from_slice(b"\x02\0\x10\0data");
    file.extend_from_slice(&length.to_le_bytes());
    file.extend_from_slice(samples);
    file
}

#[tokio::test]
async fn events_hold_the_audio_and_the_tokens() {
    let tokens = Tokens {
        text_in: 7,
        audio_out: 50,
        ..Tokens::default()
    };
    let long = vec![9_u8; 100_000];
    let script = ScriptedSpeech::new([vec![Beat::audio(b"aa"), Beat::audio(&long)]]);
    let (gateway, _) = Gateway::of(script.counting(tokens)).await;

    let response = gateway.ask("sse", "pcm").await;

    assert_eq!(
        header(&response, "content-type"),
        "text/event-stream; charset=utf-8"
    );
    let (body, whole) = body(response).await;
    assert!(whole);
    let mut events = events(&body);
    let last = events.pop().unwrap();
    assert_eq!(
        last,
        json!({ "type": "speech.audio.done", "usage": {
            "input_tokens": 7, "output_tokens": 50, "total_tokens": 57,
        }})
    );
    let mut audio = Vec::new();
    for event in &events {
        assert_eq!(event["type"], "speech.audio.delta");
        audio.extend(STANDARD.decode(event["audio"].as_str().unwrap()).unwrap());
    }
    assert_eq!(audio, [b"aa".as_slice(), &long].concat());
    assert!(events.len() > 3, "a long piece is cut");
}

#[tokio::test]
async fn a_provider_without_tokens_gives_no_usage() {
    let (gateway, _) = Gateway::of(ScriptedSpeech::new([vec![Beat::audio(b"aa")]])).await;

    let (body, _) = body(gateway.ask("sse", "pcm").await).await;

    assert_eq!(
        events(&body)[1],
        json!({ "type": "speech.audio.done", "usage": null })
    );
}

#[tokio::test]
async fn before_the_first_sound_the_next_target_answers() {
    let first = Arc::new(ScriptedSpeech::new([vec![Beat::fail(ErrorKind::Upstream)]]));
    let second = Arc::new(ScriptedSpeech::new([vec![Beat::audio(b"zz")]]));
    let gateway = Gateway::start(&first, &second, "").await;

    let response = gateway.ask("audio", "pcm").await;

    assert_eq!(header(&response, "x-speakmux-provider"), "second");
    assert_eq!(body(response).await, (b"zz".to_vec(), true));
    let (row, attempts) = gateway.row().await;
    assert_eq!(row["service"], "second");
    assert_eq!(attempts.len(), 2);
}

#[tokio::test]
async fn a_request_no_target_answers_gets_an_error_as_before() {
    let fails = || Arc::new(ScriptedSpeech::new([vec![Beat::fail(ErrorKind::Upstream)]]));
    let gateway = Gateway::start(&fails(), &fails(), "").await;

    let response = gateway.ask("sse", "pcm").await;

    error_answer(response, 502, "provider_error").await;
    let (row, _) = gateway.row().await;
    assert_eq!(row["outcome"], "provider_error");
    assert_eq!(row["streamed"], Value::Null);
    assert_eq!(row["first_ms"], Value::Null);
}

#[tokio::test]
async fn audio_that_breaks_off_is_not_a_complete_answer() {
    let breaks = vec![Beat::audio(b"aa"), Beat::fail(ErrorKind::Transport)];
    let (gateway, _) = Gateway::of(ScriptedSpeech::new([breaks])).await;

    let (audio, whole) = body(gateway.ask("audio", "pcm").await).await;

    assert_eq!(audio, b"aa");
    assert!(!whole, "the client must see that the answer is cut");
    let (row, attempts) = gateway.row().await;
    assert_eq!(row["outcome"], "stream_broken");
    assert_eq!(row["status"], 200);
    assert_eq!(row["characters"], 6);
    assert!(row["cost_usd"].as_f64().unwrap() > 0.0, "all was asked for");
    let outcomes: Vec<_> = attempts.iter().map(|one| &one["outcome"]).collect();
    assert_eq!(outcomes, ["ok", "provider_error"]);
    let failed = gateway.read("/activity?outcome=failed").await;
    assert_eq!(failed["items"].as_array().unwrap().len(), 1);
    assert_eq!(gateway.read("/usage").await["total"]["failures"], 1);
}

#[tokio::test]
async fn events_that_break_off_end_with_an_error() {
    let breaks = vec![Beat::audio(b"aa"), Beat::fail(ErrorKind::Transport)];
    let (gateway, _) = Gateway::of(ScriptedSpeech::new([breaks])).await;

    let (body, whole) = body(gateway.ask("sse", "pcm").await).await;

    assert!(whole);
    let events = events(&body);
    assert_eq!(events.len(), 2);
    assert_eq!(events[1]["type"], "error");
    assert_eq!(events[1]["error"]["code"], "provider_error");
    assert!(!events[1].to_string().contains("scripted"), "{}", events[1]);
}

#[tokio::test]
async fn a_client_that_leaves_ends_the_call_and_is_no_failure() {
    let (gateway, script) = Gateway::of(ScriptedSpeech::new([vec![
        Beat::audio(b"aa"),
        Beat::wait(60_000),
    ]]))
    .await;
    let mut response = gateway.ask("audio", "pcm").await;
    response.chunk().await.unwrap();
    assert_eq!(script.open(), 1);

    drop(response);

    ended(&script).await;
    let (row, _) = gateway.row().await;
    assert_eq!(row["outcome"], "client_closed");
    assert_eq!(row["status"], 200);
    assert!(row["cost_usd"].as_f64().unwrap() > 0.0);
    assert_eq!(gateway.read("/usage").await["total"]["failures"], 0);
}

#[tokio::test]
async fn a_client_that_leaves_before_the_first_sound_is_logged_too() {
    let (gateway, script) = Gateway::of(ScriptedSpeech::new([vec![Beat::wait(60_000)]])).await;
    let asked = tokio::time::timeout(Duration::from_millis(500), gateway.ask("audio", "pcm"));

    assert!(asked.await.is_err());

    ended(&script).await;
    let (row, attempts) = gateway.row().await;
    assert_eq!(row["outcome"], "client_closed");
    assert_eq!(row["status"], 499);
    assert_eq!(row["model"], "speak");
    assert_eq!(row["service"], Value::Null);
    assert!(attempts.is_empty());
}

/// A client that reads nothing holds back the provider: what is made beyond
/// the buffer waits in the script, and no audio is lost.
#[tokio::test]
async fn a_client_that_reads_late_gets_everything() {
    let second = vec![5_u8; 48_000];
    let script = ScriptedSpeech::new([vec![Beat::audio(&second); 400]]);
    let (gateway, script) = Gateway::of(script).await;

    let response = gateway.ask("audio", "pcm").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(script.open(), 1, "19 MB must not be read ahead");

    let (audio, whole) = body(response).await;
    assert!(whole);
    assert_eq!(audio.len(), 400 * 48_000);
}

/// Text over the limit of the model goes out piece by piece.
#[tokio::test]
async fn a_text_over_the_limit_is_one_stream() {
    let calls = [vec![Beat::audio(b"aa")], vec![Beat::audio(b"bb")]];
    let (gateway, script) = Gateway::of(ScriptedSpeech::new(calls)).await;
    let text = "Some words here. ".repeat(150);

    let response = say(&gateway.server, &asking("audio", "pcm", &text)).await;

    assert_eq!(body(response).await, (b"aabb".to_vec(), true));
    assert_eq!(script.heard().len(), 2);
    let (row, attempts) = gateway.row().await;
    assert_eq!(row["characters"], text.chars().count());
    assert_eq!(attempts.len(), 2);
}

#[tokio::test]
async fn a_compressed_format_over_the_limit_is_refused() {
    let gateway = Gateway::start(
        &Arc::new(ScriptedSpeech::new([])),
        &Arc::new(ScriptedSpeech::new([])),
        "",
    )
    .await;
    let text = "Some words here. ".repeat(150);

    let response = say(&gateway.server, &asking("audio", "mp3", &text)).await;

    error_answer(response, 413, "input_too_large").await;
}

#[tokio::test]
async fn with_streaming_off_audio_is_whole_and_events_are_refused() {
    let first = Arc::new(ScriptedSpeech::new([vec![
        Beat::audio(b"aa"),
        Beat::audio(b"bb"),
    ]]));
    let unused = Arc::new(ScriptedSpeech::new([]));
    let off = "[streaming]\nenabled = false\n";
    let gateway = Gateway::start(&first, &unused, off).await;

    let whole = gateway.ask("audio", "pcm").await;
    let refused = gateway.ask("sse", "pcm").await;

    assert_eq!(header(&whole, "content-length"), "4");
    assert!(whole.headers().get("x-speakmux-streamed").is_none());
    let error = error_answer(refused, 400, "invalid_request").await;
    assert_eq!(error["error"]["param"], "stream_format");
}

#[tokio::test]
async fn speech_that_falls_silent_is_broken_off() {
    let first = Arc::new(ScriptedSpeech::new([vec![
        Beat::audio(b"aa"),
        Beat::wait(60_000),
    ]]));
    let unused = Arc::new(ScriptedSpeech::new([]));
    let soon = "[streaming]\nidle_timeout_ms = 200\n";
    let gateway = Gateway::start(&first, &unused, soon).await;

    let (body, _) = body(gateway.ask("sse", "pcm").await).await;

    assert_eq!(events(&body)[1]["error"]["code"], "provider_timeout");
    let (row, _) = gateway.row().await;
    assert_eq!(row["outcome"], "stream_broken");
}
