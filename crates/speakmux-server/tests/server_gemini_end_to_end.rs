//! Gemini through the whole gateway: a `gemini` entry with the models,
//! voices and languages of its manifest, whose adapter talks to a local
//! server instead of Google, beside a `groq` entry whose server gives Groq's
//! recorded speech and answers a transcription as Groq answers a wrong key.
//! A client calls the gateway over HTTP. Hindi and Gujarati text, found from
//! its script, is spoken by Gemini through the same alias and chain as
//! English text is by Groq.
//!
//! No answer of Gemini has been recorded yet, so the local server's answers
//! are written by hand from the shapes of Google's documentation
//! (<https://ai.google.dev/gemini-api/docs/transcribe>,
//! <https://ai.google.dev/gemini-api/docs/speech-generation> and
//! <https://ai.google.dev/gemini-api/docs/api-errors>), and its audio is
//! silence. Nothing reaches the network and no real key is used.
//! Every test captures the log; `server_adapters` says why.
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
    GEMINI, answered, bytes_of, gateway, gemini_at, groq, groq_at, head, holds_none, json_of,
    merged, received_at, secrets, seen, sent_header, transcription, voices_of, wav,
};
use server_capture::capture;
use server_common::{Running, error_answer};
use server_replay::{TRANSCRIPTIONS, header, post};
use server_speech::{recorded_audio, say};
use wiremock::matchers::{method, path};
use wiremock::{Match, Mock, MockServer, Request, ResponseTemplate};

const ORPHEUS: &str = "groq/canopylabs/orpheus-v1-english";
const TRANSCRIBE: &str = "gemini-3.5-transcribe";
const FLASH: &str = "gemini/gemini-3.8-flash-tts";
const LITE: &str = "gemini/gemini-3.8-flash-lite-tts";
const INTERACTIONS: &str = "/v1beta/interactions";

const ENGLISH: &str = "Good morning, and welcome.";
const HINDI: &str = "नमस्ते और स्वागत है";
const GUJARATI: &str = "નમસ્તે અને સ્વાગત છે";
const PROMPT: &str = "Priya Deshmukh, Ahmedabad";

/// The transcript of each language the local server is asked for.
const HEARD: [(&str, &str); 3] = [
    ("en", "What is the weather in Mumbai today?"),
    ("hi", "आज मुंबई में मौसम कैसा है?"),
    ("gu", "આજે સુરતમાં હવામાન કેવું છે?"),
];

/// Raw PCM of silence: 16-bit samples with no header.
const PCM: [u8; 960] = [0; 960];

/// A transcription chain that tries Groq, then Gemini; a speech chain whose
/// Hindi and Gujarati text goes to a chain of each Gemini speech model; the
/// alias `narrator` has a voice on each speech model.
fn config() -> String {
    let chain = |name: &str, settings: &str, target: &str| {
        format!(
            "[chains.{name}]\nkind = \"tts\"\ndeadline_ms = 20000\n{settings}\n\
             [[chains.{name}.steps]]\ntargets = [\"{target}\"]\n\n"
        )
    };
    let defaults = "default_voice = \"narrator\"\ndefault_language = \"en\"\n";
    format!(
        "{}[voices.aliases.narrator]\n\"{ORPHEUS}\" = \"troy\"\n\
         \"{FLASH}\" = \"Kore\"\n\"{LITE}\" = \"Puck\"\n\n\
         [chains.listen]\nkind = \"stt\"\ndeadline_ms = 20000\n\n\
         [[chains.listen.steps]]\ntargets = [\"groq/whisper-large-v3\", \"gemini/{TRANSCRIBE}\"]\n\n\
         {}[chains.speak.languages]\nhi = \"speak-hindi\"\ngu = \"speak-gujarati\"\n\n{}{}",
        head(&["groq", "gemini"]),
        chain("speak", defaults, ORPHEUS),
        chain("speak-hindi", "", FLASH),
        chain("speak-gujarati", "", LITE),
    )
}

/// A completed interaction whose model output is `content`. The ids are
/// zeros, as a scrubbed recording has them.
fn interaction(content: &Value) -> Value {
    json!({
        "id": "interactions/0000000000",
        "status": "completed",
        "steps": [{ "id": "step_000", "type": "model_output", "content": content }],
    })
}

/// The answer to a transcription in `language`: its text from [`HEARD`],
/// with the timing of its first word.
fn transcribed(language: &str) -> Value {
    let (_, text) = HEARD.iter().find(|(code, _)| *code == language).unwrap();
    let first = text.split(' ').next().unwrap();
    interaction(&json!([{ "type": "text", "text": text, "annotations": [
        { "type": "word_info", "text": first, "speaker": "spk_1",
          "start_offset": "0.100s", "end_offset": "0.400s" },
    ] }]))
}

/// The answer to a speech request: `audio` in base64.
fn spoken(audio: &[u8], mime_type: &str) -> Value {
    interaction(&json!([{ "type": "audio", "data": STANDARD.encode(audio),
                          "mime_type": mime_type }]))
}

/// A server that answers the Interactions endpoint as Gemini would: a
/// transcription in the language asked for, English when none is; raw PCM
/// when it is asked for, and WAV when WAV is.
async fn gemini() -> MockServer {
    let server = MockServer::start().await;
    for (language, _) in HEARD {
        let asked = move |request: &Request| {
            let body = json_of(request);
            let codes = body.pointer("/generation_config/transcription_config/language_codes");
            let codes = codes.cloned().unwrap_or_else(|| json!(["en"]));
            body["model"] == TRANSCRIBE && codes == json!([language])
        };
        mount(&server, asked, transcribed(language)).await;
    }
    let speech = |mime_type: &'static str| {
        move |request: &Request| {
            let body = json_of(request);
            body["model"] != TRANSCRIBE && body["response_format"]["mime_type"] == mime_type
        }
    };
    mount(&server, speech("audio/l16"), spoken(&PCM, "audio/l16")).await;
    let silence = spoken(&wav(2400), "audio/wav");
    mount(&server, speech("audio/wav"), silence).await;
    server
}

/// Answers a request to the Interactions endpoint of `server` that
/// `matcher` takes with `body`.
async fn mount(server: &MockServer, matcher: impl Match + 'static, body: Value) {
    Mock::given(method("POST"))
        .and(path(INTERACTIONS))
        .and(matcher)
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

/// The gateway of [`config`] over `groq` and `gemini`.
async fn start(groq: &MockServer, gemini: &MockServer) -> Running {
    let served = vec![("groq", groq_at(groq)), ("gemini", gemini_at(gemini))];
    gateway(&config(), served).await
}

/// The bodies Gemini received, after checking that each came with the key
/// in its header, none in its address, and `store` set to false.
async fn interactions(server: &MockServer) -> Vec<Value> {
    let requests = received_at(server, INTERACTIONS).await;
    let checked = |request: &Request| {
        assert_eq!(sent_header(request, "x-goog-api-key"), GEMINI.1);
        assert_eq!(request.url.query(), None);
        let body = json_of(request);
        assert_eq!(body["store"], false, "{body}");
        body
    };
    requests.iter().map(checked).collect()
}

/// Checks that `response` is speech that `target` gave at the first
/// attempt, in `language`, with nothing ignored.
fn spoke(response: &reqwest::Response, target: &str, language: &str) {
    answered(response, target, &format!("{target} ok"));
    assert_eq!(header(response, "x-speakmux-language").unwrap(), language);
    assert_eq!(header(response, "x-speakmux-ignored"), None);
}

/// The alias `narrator` speaks English through Groq and Hindi and Gujarati
/// through each Gemini model, with only `input` changed; without a voice,
/// the chain's default is used. The voices of a Gemini chain are listed
/// with no call.
#[tokio::test]
async fn one_alias_and_one_chain_speak_english_hindi_and_gujarati() {
    let (groq, gemini) = (groq(true).await, gemini().await);
    let (_log, _guard) = capture();
    let gateway = start(&groq, &gemini).await;
    let narrator = json!({ "voice": "narrator" });

    let english = merged(
        json!({ "model": "speak", "input": ENGLISH }),
        narrator.clone(),
    );
    let english = say(&gateway, &english).await;
    spoke(&english, ORPHEUS, "en");
    assert_eq!(english.bytes().await.unwrap(), recorded_audio());
    for (input, more, target, language) in [
        (HINDI, narrator, FLASH, "hi"),
        (GUJARATI, json!({}), LITE, "gu"),
    ] {
        let request = merged(json!({ "model": "speak", "input": input }), more);
        let response = say(&gateway, &request).await;
        spoke(&response, target, language);
        assert_eq!(header(&response, "content-type").unwrap(), "audio/wav");
        assert_eq!(response.bytes().await.unwrap(), wav(2400));
    }

    let sent = interactions(&gemini).await;
    let expected = [(FLASH, HINDI, "Kore"), (LITE, GUJARATI, "Puck")];
    assert_eq!(sent.len(), expected.len());
    for (body, (target, text, voice)) in sent.iter().zip(expected) {
        let part = json!({ "type": "text", "text": text });
        let wav_format = json!({ "type": "audio", "mime_type": "audio/wav" });
        assert_eq!(body["model"], target.trim_start_matches("gemini/"));
        assert_eq!(
            body["input"],
            json!([{ "type": "user_input", "content": [part] }])
        );
        assert_eq!(body["response_format"], wav_format);
        let speech_config = json!({ "speech_config": [{ "voice": voice }] });
        assert_eq!(body["generation_config"], speech_config);
    }
    let listed = voices_of(&gateway, "speak-hindi").await;
    assert_eq!(listed["data"][0]["target"], FLASH);
    assert_eq!(listed["data"][0]["voices"].as_array().unwrap().len(), 30);
    assert_eq!(interactions(&gemini).await.len(), 2);
    gateway.stop().await.unwrap();
}

/// PCM and instructions reach Gemini, and a language sent is reported as
/// ignored; a speed, MP3 and a voice Gemini lacks are refused before any
/// call.
#[tokio::test]
async fn pcm_and_instructions_reach_gemini_and_what_it_lacks_is_refused_before_a_call() {
    let (groq, gemini) = (groq(true).await, gemini().await);
    let (_log, _guard) = capture();
    let gateway = start(&groq, &gemini).await;
    let request = |more| {
        merged(
            json!({ "model": FLASH, "input": HINDI, "voice": "Kore" }),
            more,
        )
    };

    let more = json!({ "response_format": "pcm", "instructions": "Say it warmly." });
    let pcm = say(&gateway, &request(more)).await;
    spoke(&pcm, FLASH, "hi");
    assert_eq!(pcm.bytes().await.unwrap(), PCM.as_slice());
    let sent_language = say(&gateway, &request(json!({ "language": "hi" }))).await;
    assert_eq!(
        header(&sent_language, "x-speakmux-ignored").unwrap(),
        "language"
    );
    for (more, code) in [
        (json!({ "speed": 1.25 }), "unsupported_capability"),
        (json!({ "response_format": "mp3" }), "unsupported_format"),
        (json!({ "voice": "troy" }), "unsupported_capability"),
    ] {
        error_answer(say(&gateway, &request(more)).await, 400, code).await;
    }

    let sent = interactions(&gemini).await;
    assert_eq!(sent.len(), 2);
    let pcm_format = json!({ "type": "audio", "mime_type": "audio/l16", "sample_rate": 24000 });
    assert_eq!(sent[0]["response_format"], pcm_format);
    let style = json!([{ "type": "speech_metadata", "style": "Say it warmly." }]);
    assert_eq!(sent[0]["input"][0]["content"][0]["annotations"], style);
    assert_eq!(sent[1]["input"][0]["content"][0].get("annotations"), None);
    gateway.stop().await.unwrap();
}

/// Groq rejects its key, so the chain falls back to Gemini, and then goes
/// to Gemini alone; each clip goes inline in base64 with its language.
#[tokio::test]
async fn a_transcription_falls_back_from_groq_to_gemini_in_three_languages() {
    let (groq, gemini) = (groq(true).await, gemini().await);
    let (_log, _guard) = capture();
    let gateway = start(&groq, &gemini).await;
    let clips = ["en-weather.wav", "hi-weather.wav", "gu-weather.wav"];
    let ok = format!("gemini/{TRANSCRIBE} ok");
    let attempts = [
        format!("groq/whisper-large-v3 provider_auth, {ok}"),
        ok.clone(),
        ok,
    ];

    for ((clip, (language, text)), attempts) in clips.iter().zip(HEARD).zip(attempts) {
        let form = transcription(clip, &[("model", "listen"), ("language", language)]);
        let response = post(&gateway, form).await;
        assert_eq!(header(&response, "x-speakmux-attempts").unwrap(), attempts);
        assert_eq!(
            response.json::<Value>().await.unwrap(),
            json!({ "text": text })
        );
    }

    let sent = interactions(&gemini).await;
    assert_eq!(sent.len(), 3);
    for (body, (clip, (language, _))) in sent.iter().zip(clips.iter().zip(HEARD)) {
        assert_eq!(body["model"], TRANSCRIBE);
        let config = json!({ "transcription_config": { "language_codes": [language] } });
        assert_eq!(body["generation_config"], config);
        let audio = &body["input"][0];
        assert_eq!(audio["type"], "audio");
        assert_eq!(audio["mime_type"], "audio/wav");
        let data = STANDARD.decode(audio["data"].as_str().unwrap()).unwrap();
        assert_eq!(data, bytes_of(clip));
    }
    assert_eq!(received_at(&groq, TRANSCRIPTIONS).await.len(), 1);
    gateway.stop().await.unwrap();
}

/// A prompt goes as custom vocabulary, and word timings as Google's guide
/// asks for them; segments asked for with words come back as an empty list;
/// segments alone, and a prompt with word timings, which Gemini cannot
/// combine, are refused before any call.
#[tokio::test]
async fn key_terms_and_words_reach_gemini_and_what_it_lacks_is_refused_before_a_call() {
    let (groq, gemini) = (groq(true).await, gemini().await);
    let (_log, _guard) = capture();
    let gateway = start(&groq, &gemini).await;
    let model = ("model", &*format!("gemini/{TRANSCRIBE}"));
    let (verbose, word, segment) = (
        ("response_format", "verbose_json"),
        ("timestamp_granularities[]", "word"),
        ("timestamp_granularities[]", "segment"),
    );

    let prompted = transcription("en-names.wav", &[model, ("prompt", PROMPT)]);
    assert_eq!(post(&gateway, prompted).await.status().as_u16(), 200);
    let timed = post(
        &gateway,
        transcription("en-long.wav", &[model, verbose, word]),
    )
    .await;
    let timed: Value = timed.json().await.unwrap();
    assert_eq!(
        timed["words"],
        json!([{ "word": "What", "start": 0.1, "end": 0.4 }])
    );
    assert_eq!(timed["language"], Value::Null);
    assert_eq!(timed["duration"], Value::Null);
    let both = transcription("en-long.wav", &[model, verbose, word, segment]);
    let both: Value = post(&gateway, both).await.json().await.unwrap();
    assert_eq!(
        (&both["words"], &both["segments"]),
        (&timed["words"], &json!([]))
    );
    for fields in [
        vec![model, verbose],
        vec![model, verbose, word, ("prompt", PROMPT)],
    ] {
        let refused = post(&gateway, transcription("en-long.wav", &fields)).await;
        error_answer(refused, 400, "unsupported_capability").await;
    }

    let sent = interactions(&gemini).await;
    let configs: Vec<&Value> = sent.iter().map(|body| &body["generation_config"]).collect();
    let terms = json!({ "custom_vocabulary": ["Priya Deshmukh", "Ahmedabad"] });
    let mode = json!({ "mode": { "type": "verbatim", "timestamp_granularities": ["word"] } });
    let expected = [terms, mode].map(|config| json!({ "transcription_config": config }));
    assert_eq!(configs, [&expected[0], &expected[1], &expected[1]]);
    gateway.stop().await.unwrap();
}

/// Gemini's error answers repeat the key, the key terms and the text; the
/// client gets fixed text, and neither the answers, their headers nor the
/// log hold a key, a term, the text, Google's words or its address.
#[tokio::test]
async fn nothing_secret_leaves_the_gateway() {
    let echoed = format!("Bad key {} for Priya Deshmukh and {HINDI}", GEMINI.1);
    let (groq, gemini) = (groq(true).await, MockServer::start().await);
    let error = json!({ "error": { "code": "authentication", "message": echoed } });
    let rejected = ResponseTemplate::new(401).set_body_json(error);
    Mock::given(path(INTERACTIONS))
        .respond_with(rejected)
        .mount(&gemini)
        .await;
    let (log, _guard) = capture();
    let gateway = start(&groq, &gemini).await;

    let form = transcription("en-names.wav", &[("model", "listen"), ("prompt", PROMPT)]);
    let heard = seen(post(&gateway, form).await).await;
    let spoken = seen(say(&gateway, &json!({ "model": "speak", "input": HINDI })).await).await;
    gateway.stop().await.unwrap();

    assert_eq!((heard.0, spoken.0), (502, 502));
    assert!(heard.1.contains("provider_auth") && spoken.1.contains("provider_auth"));
    let hidden = secrets(
        &[&groq, &gemini],
        &["Deshmukh", "Ahmedabad", HINDI, "Bad key"],
    );
    holds_none(&heard.1, &hidden, "the answer to the transcription");
    holds_none(&spoken.1, &hidden, "the answer to the speech request");
    let lines = log.lines();
    assert!(
        lines.iter().any(|line| line.contains(TRANSCRIBE)),
        "{lines:?}"
    );
    holds_none(&lines.join("\n"), &hidden, "the log");
    assert_eq!(interactions(&gemini).await.len(), 2);
}
