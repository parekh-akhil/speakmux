//! Deepgram through the whole gateway: a `deepgram` entry with the models,
//! voices and languages of its manifest, whose adapter talks to a local
//! server instead of Deepgram, beside a `groq` entry whose server answers
//! as Groq answers a wrong key. A client calls the gateway over HTTP.
//!
//! No answer of Deepgram has been recorded yet, so the local server's
//! answers are written by hand from the shapes of Deepgram's documentation
//! (<https://developers.deepgram.com/docs/pre-recorded-audio>,
//! <https://developers.deepgram.com/docs/utterances>,
//! <https://developers.deepgram.com/docs/language-detection> and
//! <https://developers.deepgram.com/docs/errors>), and its audio is a WAV
//! file of silence. Nothing reaches the network and no real key is used.
//! Every test captures the log; `server_adapters` says why.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_adapters;
mod server_capture;
mod server_common;
mod server_replay;
mod server_speech;

use serde_json::{Value, json};
use server_adapters::{
    DEEPGRAM, GROQ, answered, bytes_of, deepgram_at, gateway, groq, groq_at, head, holds_none,
    merged, pairs, query, received_at, secrets, seen, sent_header, transcription, voices_of, wav,
};
use server_capture::capture;
use server_common::{Running, error_answer};
use server_replay::{header, post};
use server_speech::say;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const WHISPER: &str = "groq/whisper-large-v3";
const ORPHEUS: &str = "groq/canopylabs/orpheus-v1-english";
const NOVA: &str = "deepgram/nova-3";
const AURA: &str = "deepgram/aura-2";
const LISTEN: &str = "/v1/listen";
const SPEAK: &str = "/v1/speak";

/// The text of the hand-written transcription.
const HEARD: &str = "What is the weather in Mumbai today?";
const ENGLISH: &str = "Good morning, and welcome.";
const PROMPT: &str = "Priya Deshmukh, Ahmedabad";

/// The start of an MP3 answer: enough for the gateway, which passes it on.
const MP3: &[u8] = b"ID3\x04\x00\x00\x00\x00\x00\x00";

/// A chain of each kind that tries Groq, then Deepgram; the alias
/// `narrator` has a voice on each speech model.
fn config() -> String {
    format!(
        "{}[voices.aliases.narrator]\n\"{ORPHEUS}\" = \"troy\"\n\"{AURA}\" = \"thalia-en\"\n\n\
         [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.listen.steps]]\ntargets = [\"{WHISPER}\", \"{NOVA}\"]\n\n\
         [chains.speak]\nkind = \"tts\"\ndeadline_ms = 20000\ndefault_voice = \"narrator\"\n\n\
         [[chains.speak.steps]]\ntargets = [\"{ORPHEUS}\", \"{AURA}\"]\n",
        head(&["groq", "deepgram"])
    )
}

/// Deepgram's answer to a transcription of [`HEARD`], with the channel's
/// `detected_language` when `detected` names one. The ids are zeros, as a
/// scrubbed recording has them.
fn listened(detected: Option<&str>) -> Value {
    let word = |word: &str, start: f64, end: f64, punctuated: &str| {
        json!({ "word": word, "start": start, "end": end, "confidence": 0.98,
                "punctuated_word": punctuated })
    };
    let words = [
        word("what", 0.1, 0.3, "What"),
        word("today", 1.7, 2.1, "today?"),
    ];
    let alternative = json!({ "transcript": HEARD, "confidence": 0.97, "words": words });
    let mut channel = json!({ "alternatives": [alternative] });
    if let Some(language) = detected {
        channel["detected_language"] = json!(language);
        channel["language_confidence"] = json!(0.93);
    }
    let id = "00000000-0000-0000-0000-000000000000";
    let utterance = json!({ "start": 0.1, "end": 2.1, "confidence": 0.97, "channel": 0,
                            "transcript": HEARD, "words": [], "id": id });
    json!({
        "metadata": { "request_id": id, "duration": 2.25, "channels": 1 },
        "results": { "channels": [channel], "utterances": [utterance] },
    })
}

/// An answer of `status` with `body` as JSON.
fn json_answer(status: u16, body: &Value) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_string(), "application/json")
}

/// An answer of `bytes` of audio of `content_type`.
fn audio(bytes: &[u8], content_type: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(bytes.to_vec(), content_type)
}

/// A server that answers Deepgram's two endpoints: a transcription with a
/// detected language when detection was asked for, MP3 when MP3 was, and
/// WAV for any other speech.
async fn deepgram() -> MockServer {
    let server = MockServer::start().await;
    let answers = [
        (
            LISTEN,
            Some(("detect_language", "true")),
            json_answer(200, &listened(Some("hi"))),
        ),
        (LISTEN, None, json_answer(200, &listened(None))),
        (SPEAK, Some(("encoding", "mp3")), audio(MP3, "audio/mpeg")),
        (SPEAK, None, audio(&wav(2400), "audio/wav")),
    ];
    for (priority, (endpoint, pair, template)) in (1_u8..).zip(answers) {
        let mock = Mock::given(method("POST")).and(path(endpoint));
        let mock = match pair {
            Some((name, value)) => mock.and(query_param(name, value)),
            None => mock,
        };
        let mock = mock.respond_with(template).with_priority(priority);
        mock.mount(&server).await;
    }
    server
}

/// The gateway of [`config`] over `groq` and `deepgram`.
async fn start(groq: &MockServer, deepgram: &MockServer) -> Running {
    let served = vec![("groq", groq_at(groq)), ("deepgram", deepgram_at(deepgram))];
    gateway(&config(), served).await
}

/// The one request `deepgram` received at `endpoint`, after checking that
/// it carried Deepgram's key.
async fn the_request(deepgram: &MockServer, endpoint: &str) -> Request {
    let mut received = received_at(deepgram, endpoint).await;
    assert_eq!(received.len(), 1, "{endpoint}");
    let request = received.remove(0);
    let key = format!("Token {}", DEEPGRAM.1);
    assert_eq!(sent_header(&request, "authorization"), key);
    request
}

/// Groq rejects its key, so each chain falls back to Deepgram: the clip
/// goes as the raw body with its language in the query, the alias becomes
/// Deepgram's voice inside its model, and each provider sees its own key.
#[tokio::test]
async fn each_chain_falls_back_from_groq_to_deepgram() {
    let (groq, deepgram) = (groq(false).await, deepgram().await);
    let (_log, _guard) = capture();
    let gateway = start(&groq, &deepgram).await;

    let form = transcription("hi-weather.wav", &[("model", "listen"), ("language", "hi")]);
    let heard = post(&gateway, form).await;
    answered(&heard, NOVA, &format!("{WHISPER} provider_auth, {NOVA} ok"));
    assert_eq!(
        heard.json::<Value>().await.unwrap(),
        json!({ "text": HEARD })
    );
    let spoken = say(&gateway, &json!({ "model": "speak", "input": ENGLISH })).await;
    answered(
        &spoken,
        AURA,
        &format!("{ORPHEUS} provider_auth, {AURA} ok"),
    );
    assert_eq!(header(&spoken, "content-type").unwrap(), "audio/wav");
    assert_eq!(spoken.bytes().await.unwrap(), wav(2400));

    let listened = the_request(&deepgram, LISTEN).await;
    let expected = [
        ("model", "nova-3"),
        ("smart_format", "true"),
        ("language", "hi"),
    ];
    assert_eq!(query(&listened), pairs(&expected));
    assert_eq!(sent_header(&listened, "content-type"), "audio/wav");
    assert_eq!(listened.body, bytes_of("hi-weather.wav"));
    let speak = the_request(&deepgram, SPEAK).await;
    let expected = [
        ("model", "aura-2-thalia-en"),
        ("encoding", "linear16"),
        ("container", "wav"),
    ];
    assert_eq!(query(&speak), pairs(&expected));
    assert_eq!(
        speak.body_json::<Value>().unwrap(),
        json!({ "text": ENGLISH })
    );
    for request in groq.received_requests().await.unwrap() {
        assert_eq!(
            sent_header(&request, "authorization"),
            format!("Bearer {}", GROQ.1)
        );
    }
    gateway.stop().await.unwrap();
}

/// A request without a language asks Deepgram to find it, and the answer
/// names what it found; the prompt goes as one key term per part; timings
/// ask for utterances, which become segments.
#[tokio::test]
async fn deepgram_finds_the_language_and_takes_key_terms_and_timings() {
    let (groq, deepgram) = (groq(false).await, deepgram().await);
    let (_log, _guard) = capture();
    let gateway = start(&groq, &deepgram).await;
    let fields = [
        ("model", NOVA),
        ("prompt", PROMPT),
        ("response_format", "verbose_json"),
        ("timestamp_granularities[]", "word"),
        ("timestamp_granularities[]", "segment"),
    ];

    let response = post(&gateway, transcription("hi-weather.wav", &fields)).await;

    answered(&response, NOVA, &format!("{NOVA} ok"));
    let verbose: Value = response.json().await.unwrap();
    assert_eq!(
        (&verbose["language"], &verbose["duration"]),
        (&json!("hi"), &json!(2.25))
    );
    assert_eq!(
        (&verbose["text"], &verbose["segments"][0]["text"]),
        (&json!(HEARD), &json!(HEARD))
    );
    let what = json!({ "word": "What", "start": 0.1, "end": 0.3 });
    let today = json!({ "word": "today?", "start": 1.7, "end": 2.1 });
    assert_eq!(verbose["words"], json!([what, today]));
    let expected = [
        ("model", "nova-3"),
        ("smart_format", "true"),
        ("detect_language", "true"),
        ("keyterm", "Priya Deshmukh"),
        ("keyterm", "Ahmedabad"),
        ("utterances", "true"),
    ];
    assert_eq!(
        query(&the_request(&deepgram, LISTEN).await),
        pairs(&expected)
    );
    assert!(groq.received_requests().await.unwrap().is_empty());
    gateway.stop().await.unwrap();
}

/// A voice, a format and a speed reach Deepgram; instructions are reported
/// as ignored; a voice that is not Aura-2's and a speed Deepgram does not
/// take are refused before any call.
#[tokio::test]
async fn speech_options_reach_deepgram_and_what_it_lacks_is_refused_before_a_call() {
    let (groq, deepgram) = (groq(false).await, deepgram().await);
    let (_log, _guard) = capture();
    let gateway = start(&groq, &deepgram).await;
    let request = |more| merged(json!({ "model": AURA, "input": ENGLISH }), more);

    let fast = json!({ "voice": "orion-en", "speed": 1.25, "response_format": "mp3" });
    let mp3 = say(&gateway, &request(fast)).await;
    answered(&mp3, AURA, &format!("{AURA} ok"));
    assert_eq!(header(&mp3, "content-type").unwrap(), "audio/mpeg");
    assert_eq!(mp3.bytes().await.unwrap(), MP3);
    let styled = json!({ "voice": "luna-en", "instructions": "Speak slowly." });
    let styled = say(&gateway, &request(styled)).await;
    assert_eq!(
        header(&styled, "x-speakmux-ignored").unwrap(),
        "instructions"
    );
    for more in [
        json!({ "voice": "troy" }),
        json!({ "voice": "luna-en", "speed": 2.0 }),
    ] {
        let refused = say(&gateway, &request(more)).await;
        error_answer(refused, 400, "unsupported_capability").await;
    }

    let received = received_at(&deepgram, SPEAK).await;
    let queries: Vec<_> = received.iter().map(query).collect();
    let expected = [
        pairs(&[
            ("model", "aura-2-orion-en"),
            ("encoding", "mp3"),
            ("speed", "1.25"),
        ]),
        pairs(&[
            ("model", "aura-2-luna-en"),
            ("encoding", "linear16"),
            ("container", "wav"),
        ]),
    ];
    assert_eq!(queries, expected);
    gateway.stop().await.unwrap();
}

/// The voices of the chain list Aura-2's 90 voices, each with its language,
/// beside Groq's, and the alias; no provider is called for them.
#[tokio::test]
async fn the_voices_of_aura_2_are_listed_without_a_call() {
    let (groq, deepgram) = (groq(false).await, deepgram().await);
    let (_log, _guard) = capture();
    let gateway = start(&groq, &deepgram).await;

    let listed = voices_of(&gateway, "speak").await;

    assert_eq!(listed["data"][1]["target"], AURA);
    let voices = listed["data"][1]["voices"].as_array().unwrap();
    assert_eq!(voices.len(), 90);
    let thalia = voices
        .iter()
        .find(|voice| voice["id"] == "thalia-en")
        .unwrap();
    assert_eq!(thalia["languages"], json!(["en"]));
    assert!(voices.iter().any(|voice| voice["id"] == "sirio-es"));
    assert_eq!(listed["aliases"], json!(["narrator"]));
    assert!(groq.received_requests().await.unwrap().is_empty());
    assert!(deepgram.received_requests().await.unwrap().is_empty());
    gateway.stop().await.unwrap();
}

/// Deepgram's error answers repeat the key, the key terms and the text;
/// the client gets fixed text, and neither the answers, their headers nor
/// the log hold a key, a term, the text, Deepgram's words or its address.
#[tokio::test]
async fn nothing_secret_leaves_the_gateway() {
    let echoed = format!("Bad key {} for Priya Deshmukh and {ENGLISH}", DEEPGRAM.1);
    let (groq, deepgram) = (groq(false).await, MockServer::start().await);
    for (endpoint, status) in [(LISTEN, 400), (SPEAK, 401)] {
        let body = json!({ "err_code": "X", "err_msg": echoed, "request_id": "zq-request" });
        let mock = Mock::given(path(endpoint)).respond_with(json_answer(status, &body));
        mock.mount(&deepgram).await;
    }
    let (log, _guard) = capture();
    let gateway = start(&groq, &deepgram).await;

    let form = transcription("en-names.wav", &[("model", "listen"), ("prompt", PROMPT)]);
    let heard = seen(post(&gateway, form).await).await;
    let spoken = seen(say(&gateway, &json!({ "model": "speak", "input": ENGLISH })).await).await;
    gateway.stop().await.unwrap();

    assert_eq!((heard.0, spoken.0), (400, 502));
    assert!(heard.1.contains("invalid_request") && spoken.1.contains("provider_auth"));
    let hidden = secrets(
        &[&groq, &deepgram],
        &["Deshmukh", "Ahmedabad", ENGLISH, "Bad key"],
    );
    holds_none(&heard.1, &hidden, "the answer to the transcription");
    holds_none(&spoken.1, &hidden, "the answer to the speech request");
    let lines = log.lines();
    assert!(lines.iter().any(|line| line.contains(NOVA)), "{lines:?}");
    holds_none(&lines.join("\n"), &hidden, "the log");
    let sent = the_request(&deepgram, LISTEN).await;
    assert!(query(&sent).contains(&("keyterm".to_owned(), "Ahmedabad".to_owned())));
}
