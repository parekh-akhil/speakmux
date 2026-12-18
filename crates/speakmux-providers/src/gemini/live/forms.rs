//! Live tests of the fields Google's pages name in two ways: each sends the
//! form the adapter uses and the other one, prints what Google made of each
//! and fails when the adapter's form is not taken.
//!
//! The form the adapter uses is the one of Google's guide pages; the other
//! is the one of the API reference (<https://ai.google.dev/api/interactions-api>)
//! or, for the language, the region tag Google's transcription page lists.
//! A failure says which form worked, so the adapter can be switched where
//! its module says how. Nothing is saved: these answers are not recordings.
//! Each test makes two calls.

use reqwest::header::CONTENT_TYPE;
use serde_json::{Value, json};
use speakmux_core::speech::{SttDetail, SttRequest, http_client};

use super::super::stt::body_of;
use super::super::tests::{SPEECH_MODEL, hindi_case, short_case};
use super::super::{BASE_URL, KEY_HEADER};
use super::key_from_environment;
use crate::upstream::redact;

/// What Google made of one form: the status and what the answer holds.
struct Outcome {
    status: u16,
    answer: Value,
}

impl Outcome {
    fn succeeded(&self) -> bool {
        self.status == 200 && self.answer["status"] == "completed"
    }

    /// Every content of every model output.
    fn outputs(&self) -> impl Iterator<Item = &Value> {
        self.answer["steps"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|step| step["type"] == "model_output")
            .filter_map(|step| step["content"].as_array())
            .flatten()
    }

    /// How many words the answer timed.
    fn words(&self) -> usize {
        self.outputs()
            .filter_map(|part| part["annotations"].as_array())
            .flatten()
            .filter(|annotation| annotation["type"] == "word_info")
            .count()
    }

    /// How many characters of text the answer holds.
    fn text_length(&self) -> usize {
        self.outputs()
            .filter_map(|part| part["text"].as_str())
            .map(|text| text.chars().count())
            .sum()
    }

    /// How many characters of base64 audio the answer holds.
    fn audio_length(&self) -> usize {
        self.outputs()
            .filter(|part| part["type"] == "audio")
            .filter_map(|part| part["data"].as_str())
            .map(str::len)
            .sum()
    }

    /// The status and, for a refusal, Google's message with the key removed,
    /// as a line to print.
    fn describe(&self, what: &str) -> String {
        if self.succeeded() {
            return format!("HTTP {}, {what}", self.status);
        }
        let message = self.answer["error"]["message"].as_str().unwrap_or("-");
        let message = redact(message, &key_from_environment());
        format!("HTTP {}, refused: {message}", self.status)
    }
}

/// Sends `body` to the Interactions endpoint with the key in
/// `GEMINI_API_KEY`.
async fn send(body: &Value) -> Outcome {
    let key = key_from_environment();
    let answer = http_client()
        .unwrap()
        .post(format!("{BASE_URL}/interactions"))
        .header(KEY_HEADER, key)
        .header(CONTENT_TYPE, "application/json")
        .body(serde_json::to_vec(body).unwrap())
        .send()
        .await
        .unwrap();
    let status = answer.status().as_u16();
    let body = answer.bytes().await.unwrap();
    Outcome {
        status,
        answer: serde_json::from_slice(&body).unwrap_or(Value::Null),
    }
}

/// The body the adapter sends for `request`.
fn adapter_body(request: &SttRequest) -> Value {
    serde_json::from_slice(&body_of(request).unwrap()).unwrap()
}

/// Word timings: the adapter asks for them inside `mode`, as the
/// transcription page shows; the API reference puts
/// `timestamp_granularities` beside `mode`.
#[tokio::test]
#[ignore = "calls the Gemini API"]
async fn live_forms_word_timings() {
    let request = SttRequest {
        detail: SttDetail::Words,
        ..short_case().request()
    };
    let guide = adapter_body(&request);
    let mut reference = guide.clone();
    let config = &mut reference["generation_config"]["transcription_config"];
    let granularities = config["mode"]
        .as_object_mut()
        .unwrap()
        .remove("timestamp_granularities")
        .unwrap();
    config["timestamp_granularities"] = granularities;

    let (guide, reference) = (send(&guide).await, send(&reference).await);

    let words = |outcome: &Outcome| format!("{} words timed", outcome.words());
    println!(
        "word timings inside `mode`: {}",
        guide.describe(&words(&guide))
    );
    println!(
        "word timings beside `mode`: {}",
        reference.describe(&words(&reference))
    );
    assert!(
        guide.succeeded() && guide.words() > 0,
        "the adapter's form gave no word timings; beside `mode`: {}. Move \
         `timestamp_granularities` as the module doc of `gemini/stt.rs` says",
        reference.describe(&words(&reference))
    );
}

/// The voice: the adapter names it in `speech_config`, as the speech page
/// shows; the API reference names the field `structured_speech_config`.
#[tokio::test]
#[ignore = "calls the Gemini API"]
async fn live_forms_speech_voice() {
    let body = |field: &str| {
        json!({
            "model": SPEECH_MODEL,
            "store": false,
            "input": [{ "type": "user_input", "content": [{ "type": "text", "text": "This is a test." }] }],
            "response_format": { "type": "audio", "mime_type": "audio/wav" },
            "generation_config": { (field): [{ "voice": "Kore" }] },
        })
    };

    let guide = send(&body("speech_config")).await;
    let reference = send(&body("structured_speech_config")).await;

    let audio = |outcome: &Outcome| format!("{} characters of audio", outcome.audio_length());
    println!("`speech_config`: {}", guide.describe(&audio(&guide)));
    println!(
        "`structured_speech_config`: {}",
        reference.describe(&audio(&reference))
    );
    assert!(
        guide.succeeded() && guide.audio_length() > 0,
        "the adapter's form gave no audio; `structured_speech_config`: {}. Rename the \
         field as the module doc of `gemini/tts.rs` says",
        reference.describe(&audio(&reference))
    );
}

/// The language: the gateway passes on a bare code such as `hi`, and
/// Google's transcription page lists region tags such as `hi-IN`.
#[tokio::test]
#[ignore = "calls the Gemini API"]
async fn live_forms_language_code() {
    let with = |language: &str| SttRequest {
        language: Some(language.to_owned()),
        ..hindi_case().request()
    };

    let bare = send(&adapter_body(&with("hi"))).await;
    let tagged = send(&adapter_body(&with("hi-IN"))).await;

    let text = |outcome: &Outcome| format!("{} characters of text", outcome.text_length());
    println!("`hi`: {}", bare.describe(&text(&bare)));
    println!("`hi-IN`: {}", tagged.describe(&text(&tagged)));
    assert!(
        bare.succeeded() && bare.text_length() > 0,
        "a bare language code was not taken; `hi-IN`: {}. Map bare codes to the region \
         tags of the manifest before sending",
        tagged.describe(&text(&tagged))
    );
}
