//! The conformance kit: the checks that look at the request require the value
//! in the request field the case names.
#![cfg(feature = "testkit")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use async_trait::async_trait;
use bytes::Bytes;
use serde_json::{Value, json};
use speakmux_core::speech::{
    AudioFormat, AudioInput, ProviderContext, ProviderError, Speech, SttProvider, SttRequest,
    Transcript, TtsProvider, TtsRequest, Voice,
};
use speakmux_core::testkit::{
    Recording, ReplayServer, SttCase, TtsCase, checks, replay, run, unsupported,
};
use url::Url;

/// The request field names one vendor uses.
#[derive(Clone, Copy)]
struct Names {
    language: &'static str,
    prompt: &'static str,
    speed: &'static str,
}

const OPENAI: Names = Names {
    language: "language",
    prompt: "prompt",
    speed: "speed",
};

const OTHER: Names = Names {
    language: "lang",
    prompt: "hint",
    speed: "rate",
};

/// A provider that sends a JSON body with the field names it is given, and a
/// `note` field that repeats the language, to stand for an unrelated field
/// that happens to hold the same value.
struct Wire {
    base: Url,
    context: ProviderContext,
    names: Names,
}

impl Wire {
    async fn post(&self, body: Value) {
        self.context
            .http
            .post(self.base.join("call").unwrap())
            .json(&body)
            .send()
            .await
            .unwrap();
    }
}

#[async_trait]
impl SttProvider for Wire {
    async fn transcribe(&self, request: SttRequest) -> Result<Transcript, ProviderError> {
        let mut body = json!({ "model": request.model, "note": "en" });
        if let Some(language) = request.language {
            body[self.names.language] = language.into();
        }
        if let Some(prompt) = request.prompt {
            body[self.names.prompt] = prompt.into();
        }
        self.post(body).await;
        Ok(Transcript {
            provider_requests: Vec::new(),
            text: "hello there".into(),
            language: None,
            duration_seconds: None,
            segments: Vec::new(),
            words: Vec::new(),
            confidence: None,
            tokens: None,
        })
    }
}

#[async_trait]
impl TtsProvider for Wire {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        let mut body = json!({ "model": request.model, "volume": 1.25 });
        if let Some(speed) = request.speed {
            body[self.names.speed] = speed.into();
        }
        self.post(body).await;
        Ok(Speech {
            provider_requests: Vec::new(),
            audio: Bytes::from_static(b"RIFF"),
            format: request.format,
            ignored: Vec::new(),
            tokens: None,
        })
    }

    async fn voices(&self, _model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(Vec::new())
    }
}

async fn server() -> ReplayServer {
    replay(&Recording {
        name: "any".into(),
        status: 200,
        headers: Vec::new(),
        body: Bytes::from_static(b"{}"),
        note: None,
    })
    .await
}

fn wire(server: &ReplayServer, names: Names) -> Wire {
    server.provider(|base, context| Wire {
        base,
        context,
        names,
    })
}

fn stt_case() -> SttCase {
    let audio = AudioInput {
        bytes: Bytes::from_static(b"RIFF"),
        format: AudioFormat::Wav,
    };
    SttCase::new("model-a", audio, "en")
}

fn tts_case() -> TtsCase {
    TtsCase::new("model-b", "ava", "Hello there.", AudioFormat::Wav)
}

#[test]
fn the_checks_pass_when_the_values_are_in_the_default_fields() {
    run(async {
        let server = server().await;
        let provider = wire(&server, OPENAI);
        checks::stt_language_hint(&provider, &stt_case(), Some(&server)).await;
        checks::stt_prompt(&provider, &stt_case(), Some(&server)).await;
        checks::tts_speed(&provider, &tts_case(), Some(&server)).await;
    });
}

#[test]
fn a_case_can_name_the_fields_a_vendor_uses() {
    run(async {
        let server = server().await;
        let provider = wire(&server, OTHER);
        let stt = SttCase {
            language_field: Some("lang".into()),
            prompt_field: Some("hint".into()),
            ..stt_case()
        };
        let tts = TtsCase {
            speed_field: Some("rate".into()),
            ..tts_case()
        };
        checks::stt_language_hint(&provider, &stt, Some(&server)).await;
        checks::stt_prompt(&provider, &stt, Some(&server)).await;
        checks::tts_speed(&provider, &tts, Some(&server)).await;
    });
}

#[test]
fn a_case_that_names_no_field_accepts_the_value_anywhere() {
    run(async {
        let server = server().await;
        let provider = wire(&server, OTHER);
        let stt = SttCase {
            language_field: None,
            prompt_field: None,
            ..stt_case()
        };
        let tts = TtsCase {
            speed_field: None,
            ..tts_case()
        };
        checks::stt_language_hint(&provider, &stt, Some(&server)).await;
        checks::stt_prompt(&provider, &stt, Some(&server)).await;
        checks::tts_speed(&provider, &tts, Some(&server)).await;
    });
}

#[test]
#[should_panic(
    expected = "stt.language_hint: the request did not carry the language `en` in the field `language`"
)]
fn language_hint_panics_when_only_another_field_holds_the_language() {
    run(async {
        let server = server().await;
        let provider = wire(&server, OTHER);
        checks::stt_language_hint(&provider, &stt_case(), Some(&server)).await;
    });
}

#[test]
#[should_panic(expected = "stt.prompt: the request did not carry the prompt in the field `prompt`")]
fn prompt_panics_when_only_another_field_holds_the_prompt() {
    run(async {
        let server = server().await;
        let provider = wire(&server, OTHER);
        checks::stt_prompt(&provider, &stt_case(), Some(&server)).await;
    });
}

#[test]
#[should_panic(
    expected = "tts.speed: the request did not carry the speed 1.25 in the field `speed`"
)]
fn speed_panics_when_only_another_field_holds_the_speed() {
    run(async {
        let server = server().await;
        let provider = wire(&server, OTHER);
        checks::tts_speed(&provider, &tts_case(), Some(&server)).await;
    });
}

#[test]
#[should_panic(
    expected = "stt.language_hint: the case's language is empty, so there is nothing to send"
)]
fn an_unsupported_language_hint_check_panics_on_a_case_without_a_language() {
    run(async {
        let server = server().await;
        let provider = wire(&server, OPENAI);
        let case = SttCase {
            language: String::new(),
            ..stt_case()
        };
        unsupported::stt_language_hint(&provider, &case, &server).await;
    });
}

#[test]
#[should_panic(expected = "stt.prompt: the case's prompt is empty, so there is nothing to send")]
fn an_unsupported_prompt_check_panics_on_a_case_without_a_prompt() {
    run(async {
        let server = server().await;
        let provider = wire(&server, OPENAI);
        let case = SttCase {
            prompt: " ".into(),
            ..stt_case()
        };
        unsupported::stt_prompt(&provider, &case, &server).await;
    });
}
