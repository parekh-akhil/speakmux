//! Streamed speech through the whole gateway with the adapters that pass it
//! on as it is made: Deepgram, Gemini and Gnani, each talking to a local
//! server in its provider's place, whose answers are written by hand from
//! the provider's pages. Nothing reaches the network and no real key is
//! used. Every test captures the log; `server_adapters` says why.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_adapters;
mod server_capture;
mod server_common;
mod server_replay;
mod server_speech;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use server_adapters::{
    answered, deepgram_at, gateway, gemini_at, gnani_at, groq, groq_at, head, received_at, wav,
};
use server_capture::capture;
use server_common::Running;
use server_replay::header;
use server_speech::say;
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

const ORPHEUS: &str = "groq/canopylabs/orpheus-v1-english";
const AURA: &str = "deepgram/aura-2";
const FLASH: &str = "gemini/gemini-3.8-flash-tts";
const TIMBRE: &str = "gnani/timbre-v3.0";

/// The samples every provider speaks, in two pieces.
const SAMPLES: [&[u8]; 2] = [&[1, 0, 2, 0, 3, 0], &[4, 0, 5, 0]];

/// An answer whose body is the events `(name, data)`.
fn events(events: &[(&str, Value)]) -> ResponseTemplate {
    let body: String = events
        .iter()
        .map(|(name, data)| format!("event: {name}\ndata: {data}\n\n"))
        .collect();
    ResponseTemplate::new(200).set_body_raw(body, "text/event-stream")
}

/// Gnani's events for [`SAMPLES`], ending with `last`.
fn gnani_events(last: (&'static str, Value)) -> ResponseTemplate {
    let [one, two] = SAMPLES.map(|audio| {
        let audio = STANDARD.encode(audio);
        ("chunk", json!({ "audio": audio, "is_final": false }))
    });
    events(&[("start", json!({ "status": "started" })), one, two, last])
}

fn complete() -> (&'static str, Value) {
    ("complete", json!({ "audio": "", "is_final": true }))
}

/// Gemini's events for [`SAMPLES`], with the tokens at the end.
fn gemini_events() -> ResponseTemplate {
    let [one, two] = SAMPLES.map(|audio| {
        let delta = json!({ "type": "audio", "data": STANDARD.encode(audio) });
        (
            "step.delta",
            json!({ "event_type": "step.delta", "delta": delta }),
        )
    });
    let usage = json!({ "total_input_tokens": 4, "total_output_tokens": 30 });
    let ended = json!({ "event_type": "interaction.completed",
                        "interaction": { "status": "completed", "usage": usage } });
    events(&[one, two, ("interaction.completed", ended)])
}

/// A server that answers every request to `endpoint` with `answer`.
async fn answering(endpoint: &str, answer: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(path(endpoint))
        .respond_with(answer)
        .mount(&server)
        .await;
    server
}

/// A gateway whose chain `speak` tries Groq, whose key is rejected, and then
/// Gnani, over `gnani`; Deepgram and Gemini speak too.
async fn start(gnani: &MockServer) -> (Running, [MockServer; 3]) {
    let config = format!(
        "{}[voices.aliases.narrator]\n\"{ORPHEUS}\" = \"troy\"\n\"{TIMBRE}\" = \"Avinash\"\n\n\
         [chains.speak]\nkind = \"tts\"\ndeadline_ms = 20000\ndefault_voice = \"narrator\"\n\n\
         [[chains.speak.steps]]\ntargets = [\"{ORPHEUS}\", \"{TIMBRE}\"]\n",
        head(&["groq", "deepgram", "gemini", "gnani"])
    );
    let whole = ResponseTemplate::new(200).set_body_raw(wav(2400), "audio/wav");
    let servers = [
        groq(false).await,
        answering("/v1/speak", whole).await,
        answering("/v1beta/interactions", gemini_events()).await,
    ];
    let served = vec![
        ("groq", groq_at(&servers[0])),
        ("deepgram", deepgram_at(&servers[1])),
        ("gemini", gemini_at(&servers[2])),
        ("gnani", gnani_at(gnani)),
    ];
    (gateway(&config, served).await, servers)
}

#[tokio::test]
async fn a_chain_falls_back_to_a_provider_that_streams() {
    let gnani = answering("/api/v1/tts/sse", gnani_events(complete())).await;
    let (_log, _guard) = capture();
    let (gateway, _servers) = start(&gnani).await;

    let request = json!({ "model": "speak", "input": "Hello.", "stream_format": "audio" });
    let spoken = say(&gateway, &request).await;

    answered(
        &spoken,
        TIMBRE,
        &format!("{ORPHEUS} provider_auth, {TIMBRE} ok"),
    );
    assert_eq!(header(&spoken, "x-speakmux-streamed").unwrap(), "provider");
    assert_eq!(header(&spoken, "content-type").unwrap(), "audio/wav");
    let audio = spoken.bytes().await.unwrap();
    assert!(audio.starts_with(b"RIFF\xff\xff\xff\xffWAVE"));
    assert_eq!(audio[44..], SAMPLES.concat());
    assert_eq!(received_at(&gnani, "/api/v1/tts/sse").await.len(), 1);
    gateway.stop().await.unwrap();
}

#[tokio::test]
async fn each_provider_that_streams_says_so_and_sends_one_wav_file() {
    let gnani = answering("/api/v1/tts/sse", gnani_events(complete())).await;
    let (_log, _guard) = capture();
    let (gateway, _servers) = start(&gnani).await;
    let speakers = [
        (AURA, "thalia-en", wav(2400)[44..].to_vec()),
        (FLASH, "Kore", SAMPLES.concat()),
        (TIMBRE, "Avinash", SAMPLES.concat()),
    ];

    for (model, voice, samples) in speakers {
        let request = json!({ "model": model, "voice": voice, "input": "Hello.",
                              "stream_format": "audio" });
        let spoken = say(&gateway, &request).await;
        answered(&spoken, model, &format!("{model} ok"));
        assert_eq!(header(&spoken, "x-speakmux-streamed").unwrap(), "provider");
        let audio = spoken.bytes().await.unwrap();
        assert_eq!(audio[44..], samples, "{model}");
    }
    gateway.stop().await.unwrap();
}

/// Gemini counts its tokens in the last event, so they are known only when
/// the speech is over: the last event of the gateway has them.
#[tokio::test]
async fn the_tokens_of_gemini_come_with_the_last_event() {
    let gnani = MockServer::start().await;
    let (_log, _guard) = capture();
    let (gateway, _servers) = start(&gnani).await;

    let request = json!({ "model": FLASH, "voice": "Kore", "input": "Hello.",
                          "response_format": "pcm", "stream_format": "sse" });
    let body = say(&gateway, &request).await.text().await.unwrap();

    let told: Vec<Value> = body
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(|data| serde_json::from_str(data).unwrap())
        .collect();
    let (last, deltas) = told.split_last().unwrap();
    let audio: Vec<u8> = deltas
        .iter()
        .flat_map(|delta| STANDARD.decode(delta["audio"].as_str().unwrap()).unwrap())
        .collect();
    assert_eq!(audio, SAMPLES.concat());
    assert_eq!(last["type"], "speech.audio.done");
    assert_eq!(last["usage"]["input_tokens"], 4);
    assert_eq!(last["usage"]["output_tokens"], 30);
    gateway.stop().await.unwrap();
}

/// Once Gnani has been heard, its error ends the speech: the client gets the
/// audio, then an error event, and no other provider is asked.
#[tokio::test]
async fn an_error_after_the_first_sound_reaches_the_client() {
    let failed = ("error", json!({ "message": "synthesis failed" }));
    let gnani = answering("/api/v1/tts/sse", gnani_events(failed)).await;
    let (log, _guard) = capture();
    let (gateway, _servers) = start(&gnani).await;

    let request = json!({ "model": "speak", "input": "Hello.", "response_format": "pcm",
                          "stream_format": "sse" });
    let spoken = say(&gateway, &request).await;

    assert_eq!(spoken.status(), 200);
    let body = spoken.text().await.unwrap();
    assert!(body.contains("speech.audio.delta"), "{body}");
    assert!(body.contains("\"type\":\"error\""), "{body}");
    assert!(!body.contains("speech.audio.done"), "{body}");
    assert_eq!(received_at(&gnani, "/api/v1/tts/sse").await.len(), 1);
    gateway.stop().await.unwrap();
    let lines = log.lines();
    assert!(
        lines.iter().any(|line| line.contains("stream_broken")),
        "{lines:?}"
    );
}
