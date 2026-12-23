//! Gnani through the whole gateway: a `gnani` entry with the models, voices
//! and languages of its manifest, whose adapter talks to a local server
//! instead of Gnani, beside a `groq` entry whose server answers as Groq
//! answers a wrong key, or speaks. A client calls the gateway over HTTP.
//!
//! No recording of Gnani's answers is committed yet, so the local server's
//! answers are written by hand from the shapes of Gnani's pages
//! (<https://docs.gnani.ai/api/STT/speech-to-text>,
//! <https://docs.gnani.ai/api/TTS/tts-inference> and
//! <https://docs.gnani.ai/resources/errors>), and its audio is a WAV file of
//! silence. Nothing reaches the network and no real key is used. Every test
//! captures the log; `server_adapters` says why.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_adapters;
mod server_capture;
mod server_common;
mod server_replay;
mod server_speech;

use std::time::Duration;

use reqwest::multipart::Form;
use serde_json::{Value, json};
use server_adapters::{
    GNANI, GROQ, answered, bytes_of, gateway, gnani_at, groq, groq_at, head, holds_none,
    received_at, secrets, seen, sent_header, transcription, voices_of, wav,
};
use server_capture::capture;
use server_common::{KEY, KEY_VARIABLE, Running, browser, env, error_answer};
use server_replay::{file, header, post, with_fields};
use server_speech::say;
use speakmux_core::config::Strategy;
use speakmux_server::admin::Admin;
use speakmux_server::{ConfigFile, app, check};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const WHISPER: &str = "groq/whisper-large-v3";
const ORPHEUS: &str = "groq/canopylabs/orpheus-v1-english";
const PRISMA: &str = "gnani/prisma-v3.0";
const OLDER_PRISMA: &str = "gnani/prisma-v2.5";
const TIMBRE: &str = "gnani/timbre-v3.0";
const LISTEN: &str = "/stt/v3";
const SPEAK: &str = "/api/v1/tts/inference";
const PASSWORD: &str = "correct horse battery staple";

/// The text of the hand-written transcription.
const HEARD: &str = "What is the weather in Mumbai today?";
const ENGLISH: &str = "Good morning, and welcome.";
const PROMPT: &str = "Priya Deshmukh, Ahmedabad";

/// A chain of each kind that tries Groq, then Gnani; the alias `narrator`
/// has a voice on each speech model. The chain `quick` tries Gnani first,
/// then Groq.
fn config() -> String {
    format!(
        "{}[voices.aliases.narrator]\n\"{ORPHEUS}\" = \"troy\"\n\"{TIMBRE}\" = \"Avinash\"\n\n\
         [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.listen.steps]]\ntargets = [\"{WHISPER}\", \"{PRISMA}\"]\n\n\
         [chains.speak]\nkind = \"tts\"\ndeadline_ms = 20000\ndefault_voice = \"narrator\"\n\n\
         [[chains.speak.steps]]\ntargets = [\"{ORPHEUS}\", \"{TIMBRE}\"]\n\n\
         [chains.quick]\nkind = \"tts\"\ndeadline_ms = 20000\ndefault_voice = \"narrator\"\n\n\
         [[chains.quick.steps]]\ntargets = [\"{TIMBRE}\", \"{ORPHEUS}\"]\n",
        head(&["groq", "gnani"])
    )
}

/// Gnani's answer to a transcription of [`HEARD`] in `language`.
fn transcribed(language: &str) -> Value {
    json!({
        "success": true,
        "request_id": "00000000-0000-0000-0000-000000000000",
        "transcript": HEARD,
        "model": "prisma-v3.0",
        "detected_language_code": language,
        "truncated": false,
    })
}

/// An answer of `status` with `body` as JSON.
fn json_answer(status: u16, body: &Value) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_string(), "application/json")
}

/// Gnani's documented answer to too many requests.
fn rate_limited() -> ResponseTemplate {
    let body = json!({ "detail": { "error_code": "RATE_LIMITED",
                                   "message": "Rate limit exceeded.", "status_code": 429 } });
    json_answer(429, &body)
}

/// A server that answers Gnani's two endpoints: a Hindi transcription and a
/// WAV file of speech.
async fn gnani() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(LISTEN))
        .respond_with(json_answer(200, &transcribed("hi-IN")))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(SPEAK))
        .respond_with(ResponseTemplate::new(200).set_body_raw(wav(2400), "audio/wav"))
        .mount(&server)
        .await;
    server
}

/// The gateway of [`config`] over `groq` and `gnani`.
async fn start(groq: &MockServer, gnani: &MockServer) -> Running {
    let served = vec![("groq", groq_at(groq)), ("gnani", gnani_at(gnani))];
    gateway(&config(), served).await
}

/// The one request `gnani` received at `endpoint`, after checking that it
/// carried Gnani's key in its header.
async fn the_request(gnani: &MockServer, endpoint: &str) -> Request {
    let mut received = received_at(gnani, endpoint).await;
    assert_eq!(received.len(), 1, "{endpoint}");
    let request = received.remove(0);
    assert_eq!(sent_header(&request, "x-api-key-id"), GNANI.1);
    assert!(request.headers.get("authorization").is_none());
    request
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

/// A WAV file of `seconds` of silence: 16-bit mono PCM at 8000 Hz, small
/// enough for the gateway's body limit.
fn silence(seconds: u32) -> Vec<u8> {
    let data = seconds * 8000 * 2;
    let mut file = Vec::new();
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + data).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16_u32.to_le_bytes());
    file.extend_from_slice(&1_u16.to_le_bytes());
    file.extend_from_slice(&1_u16.to_le_bytes());
    file.extend_from_slice(&8_000_u32.to_le_bytes());
    file.extend_from_slice(&16_000_u32.to_le_bytes());
    file.extend_from_slice(&2_u16.to_le_bytes());
    file.extend_from_slice(&16_u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&data.to_le_bytes());
    file.resize(file.len() + data as usize, 0);
    file
}

/// A transcription form of `clip`, a WAV file, with `fields`.
fn form_of(clip: Vec<u8>, fields: &[(&str, &str)]) -> Form {
    let part = file(clip, Some("clip.wav"), None);
    with_fields(Form::new().part("file", part), fields)
}

/// Groq rejects its key, so each chain falls back to Gnani: the clip goes as
/// `audio_file` with its language as Gnani names it, the alias becomes
/// Gnani's voice, and each provider sees its own key.
#[tokio::test]
async fn each_chain_falls_back_from_groq_to_gnani() {
    let (groq, gnani) = (groq(false).await, gnani().await);
    let (_log, _guard) = capture();
    let gateway = start(&groq, &gnani).await;

    let form = transcription("hi-weather.wav", &[("model", "listen"), ("language", "hi")]);
    let heard = post(&gateway, form).await;
    answered(
        &heard,
        PRISMA,
        &format!("{WHISPER} provider_auth, {PRISMA} ok"),
    );
    assert_eq!(
        heard.json::<Value>().await.unwrap(),
        json!({ "text": HEARD })
    );
    let spoken = say(&gateway, &json!({ "model": "speak", "input": ENGLISH })).await;
    answered(
        &spoken,
        TIMBRE,
        &format!("{ORPHEUS} provider_auth, {TIMBRE} ok"),
    );
    assert_eq!(header(&spoken, "content-type").unwrap(), "audio/wav");
    assert_eq!(spoken.bytes().await.unwrap(), wav(2400));

    let listened = the_request(&gnani, LISTEN).await;
    let expected = [
        ("language_code", "hi-IN"),
        ("format", "transcribe"),
        ("model", "prisma-v3.0"),
    ];
    assert_eq!(fields(&listened), owned(&expected));
    let clip = bytes_of("hi-weather.wav");
    let sent = &listened.body;
    assert!(
        sent.windows(clip.len())
            .any(|window| window == clip.as_slice())
    );
    let speak = the_request(&gnani, SPEAK).await;
    let body: Value = speak.body_json().unwrap();
    let expected = json!({
        "text": ENGLISH, "model": "timbre-v3.0", "voice": "Avinash", "language": "auto",
        "audio_config": { "sample_rate": 24000, "num_channels": 1, "sample_width": 2,
                          "encoding": "linear_pcm", "container": "wav" },
    });
    assert_eq!(body, expected);
    for request in groq.received_requests().await.unwrap() {
        assert_eq!(
            sent_header(&request, "authorization"),
            format!("Bearer {}", GROQ.1)
        );
    }
    gateway.stop().await.unwrap();
}

/// Without a language `prisma-v3.0` asks Gnani to find it; the prompt goes
/// as key terms. The language Gnani found shows only in `verbose_json`,
/// which asks for segments that Gnani does not have, so the answer here is
/// the text.
#[tokio::test]
async fn gnani_finds_the_language_and_takes_key_terms() {
    let (groq, gnani) = (groq(false).await, gnani().await);
    let (_log, _guard) = capture();
    let gateway = start(&groq, &gnani).await;
    let request = [("model", PRISMA), ("prompt", PROMPT)];

    let response = post(&gateway, transcription("hi-weather.wav", &request)).await;

    answered(&response, PRISMA, &format!("{PRISMA} ok"));
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({ "text": HEARD })
    );
    let expected = [
        ("language_code", "indic-auto"),
        ("format", "transcribe"),
        ("model", "prisma-v3.0"),
        ("keyterms", "Priya Deshmukh,Ahmedabad"),
    ];
    assert_eq!(fields(&the_request(&gnani, LISTEN).await), owned(&expected));
    gateway.stop().await.unwrap();
}

/// What Gnani lacks is refused before any call: a clip over 30 seconds,
/// segments and word timings, and on `prisma-v2.5` a request with no language or with a
/// prompt.
#[tokio::test]
async fn what_gnani_lacks_is_refused_before_a_call() {
    let (groq, gnani) = (groq(false).await, gnani().await);
    let (_log, _guard) = capture();
    let gateway = start(&groq, &gnani).await;

    let long = post(
        &gateway,
        form_of(silence(31), &[("model", PRISMA), ("language", "en")]),
    )
    .await;
    error_answer(long, 413, "input_too_large").await;
    for timed in [
        &[("model", PRISMA), ("response_format", "verbose_json")][..],
        &[
            ("model", PRISMA),
            ("response_format", "verbose_json"),
            ("timestamp_granularities[]", "word"),
        ][..],
    ] {
        let timed = post(&gateway, transcription("en-weather.wav", timed)).await;
        error_answer(timed, 400, "unsupported_capability").await;
    }
    for fields in [
        &[("model", OLDER_PRISMA)][..],
        &[
            ("model", OLDER_PRISMA),
            ("language", "en"),
            ("prompt", PROMPT),
        ][..],
    ] {
        let refused = post(&gateway, transcription("en-weather.wav", fields)).await;
        error_answer(refused, 400, "unsupported_capability").await;
    }
    let exactly = post(
        &gateway,
        form_of(silence(30), &[("model", PRISMA), ("language", "en")]),
    );
    answered(&exactly.await, PRISMA, &format!("{PRISMA} ok"));

    assert_eq!(
        received_at(&gnani, LISTEN).await.len(),
        1,
        "only the 30-second clip"
    );
    gateway.stop().await.unwrap();
}

/// When Gnani is busy, its 429 is a quota error and the chain moves on to
/// Groq, which speaks.
#[tokio::test]
async fn a_rate_limited_gnani_moves_the_chain_on() {
    let (groq, gnani) = (groq(true).await, MockServer::start().await);
    Mock::given(path(SPEAK))
        .respond_with(rate_limited())
        .mount(&gnani)
        .await;
    let (_log, _guard) = capture();
    let gateway = start(&groq, &gnani).await;

    let spoken = say(&gateway, &json!({ "model": "quick", "input": ENGLISH })).await;

    answered(
        &spoken,
        ORPHEUS,
        &format!("{TIMBRE} provider_quota, {ORPHEUS} ok"),
    );
    assert_eq!(received_at(&gnani, SPEAK).await.len(), 1);
    gateway.stop().await.unwrap();
}

/// The voices of the chain list Timbre's 34 voices beside Groq's, and no
/// provider is called for them.
#[tokio::test]
async fn the_voices_of_timbre_are_listed_without_a_call() {
    let (groq, gnani) = (groq(false).await, gnani().await);
    let (_log, _guard) = capture();
    let gateway = start(&groq, &gnani).await;

    let listed = voices_of(&gateway, "speak").await;

    assert_eq!(listed["data"][1]["target"], TIMBRE);
    let voices = listed["data"][1]["voices"].as_array().unwrap();
    assert_eq!(voices.len(), 34);
    assert!(voices.iter().any(|voice| voice["id"] == "Avinash"));
    assert!(gnani.received_requests().await.unwrap().is_empty());
    gateway.stop().await.unwrap();
}

/// Gnani's error answers repeat the key, the key terms and the text; the
/// client gets fixed text, and neither the answers, their headers nor the
/// log hold a key, a term, the text, Gnani's words or its address.
#[tokio::test]
async fn nothing_secret_leaves_the_gateway() {
    let echoed = format!("Bad key {} for Priya Deshmukh and {ENGLISH}", GNANI.1);
    let (groq, gnani) = (groq(false).await, MockServer::start().await);
    for (endpoint, status) in [(LISTEN, 400), (SPEAK, 401)] {
        let body = json!({ "detail": { "error_code": "X", "message": echoed,
                                       "status_code": status } });
        let mock = Mock::given(path(endpoint)).respond_with(json_answer(status, &body));
        mock.mount(&gnani).await;
    }
    let (log, _guard) = capture();
    let gateway = start(&groq, &gnani).await;

    let form = transcription("en-names.wav", &[("model", "listen"), ("prompt", PROMPT)]);
    let heard = seen(post(&gateway, form).await).await;
    let spoken = seen(say(&gateway, &json!({ "model": "speak", "input": ENGLISH })).await).await;
    gateway.stop().await.unwrap();

    assert_eq!((heard.0, spoken.0), (400, 502));
    assert!(heard.1.contains("invalid_request") && spoken.1.contains("provider_auth"));
    let hidden = secrets(
        &[&groq, &gnani],
        &["Deshmukh", "Ahmedabad", ENGLISH, "Bad key"],
    );
    holds_none(&heard.1, &hidden, "the answer to the transcription");
    holds_none(&spoken.1, &hidden, "the answer to the speech request");
    let lines = log.lines();
    assert!(lines.iter().any(|line| line.contains(PRISMA)), "{lines:?}");
    holds_none(&lines.join("\n"), &hidden, "the log");
}

/// The usage log prices a Gnani request in rupees and keeps it in dollars,
/// converted at the rate of `[usage]`, which it keeps beside the cost.
#[tokio::test]
async fn the_usage_log_converts_gnani_s_rupees_at_the_configured_rate() {
    let gnani = gnani().await;
    let (_log, _guard) = capture();
    let folder = tempfile::tempdir().unwrap();
    let text = format!(
        "{}[usage]\ninr_per_usd = 80.0\n\n[voices.aliases.narrator]\n\"{TIMBRE}\" = \"Avinash\"\n",
        head(&["gnani"])
    );
    let config = folder.path().join("config.toml");
    std::fs::write(&config, &text).unwrap();
    let store = speakmux_store::Store::open(&folder.path().join("speakmux.db")).unwrap();
    let opened = Admin::open(store, false, Some(config)).unwrap();
    let code = opened.setup_code.clone().unwrap();
    let file = ConfigFile {
        text: &text,
        name: "config.toml",
    };
    let state = check(file, &env(&[GNANI, (KEY_VARIABLE, KEY)]))
        .unwrap()
        .with_providers(|providers| {
            providers.with("gnani", Strategy::Ordered, vec![gnani_at(&gnani)])
        })
        .with_admin(opened.admin)
        .ready()
        .await
        .unwrap();
    let gateway = Running::serve(&state, app(state.clone())).await;
    let browser = browser();
    let setup = json!({ "code": code, "password": PASSWORD });
    let signed_in = browser
        .post(gateway.url("/admin/api/setup"))
        .json(&setup)
        .send()
        .await;
    assert_eq!(signed_in.unwrap().status(), 204);

    let fields = [("model", PRISMA), ("language", "en")];
    assert_eq!(
        post(&gateway, form_of(silence(18), &fields)).await.status(),
        200
    );
    let request = json!({ "model": TIMBRE, "voice": "Avinash", "input": ENGLISH });
    assert_eq!(say(&gateway, &request).await.status(), 200);

    let mut items = Vec::new();
    for _ in 0..100 {
        let page = browser
            .get(gateway.url("/admin/api/activity"))
            .send()
            .await
            .unwrap();
        let page: Value = page.json().await.unwrap();
        items = page["items"].as_array().unwrap().clone();
        if items.len() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(items.len(), 2, "the usage log kept both requests");
    let by_side = |side: &str| {
        items
            .iter()
            .find(|item| item["side"] == side)
            .unwrap()
            .clone()
    };
    let (heard, spoken) = (by_side("stt"), by_side("tts"));
    for item in [&heard, &spoken] {
        assert_eq!(item["service"], "gnani");
        assert_eq!(item["cost_basis"], "length");
        assert_eq!(item["inr_per_usd"], 80.0);
        assert_eq!(item["price_as_of"], "2026-12-21");
    }
    // 18 seconds at 20 rupees an hour, at 80 rupees to the dollar.
    let cost = heard["cost_usd"].as_f64().unwrap();
    assert!((cost - 18.0 / 3600.0 * 20.0 / 80.0).abs() < 1e-12, "{cost}");
    // 26 characters at 1,800 rupees per million, at 80 rupees to the dollar.
    let characters = f64::from(u32::try_from(ENGLISH.chars().count()).unwrap());
    let cost = spoken["cost_usd"].as_f64().unwrap();
    assert!(
        (cost - characters * 1800.0 / 1e6 / 80.0).abs() < 1e-12,
        "{cost}"
    );
    gateway.stop().await.unwrap();
}
