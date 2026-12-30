//! `POST /v1/audio/speech` against a replay of Groq's recorded WAV answer
//! through an `openai_compatible` entry: the audio comes back with its
//! media type and the routing headers, every field reaches the provider,
//! long text is spoken in pieces, and a model the endpoint may not name
//! calls nothing.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_replay;
mod server_speech;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use server_common::{Running, error_answer};
use server_replay::{PROVIDER_VARIABLE, gateway, header, secrets};
use server_speech::{recorded_audio, say, speaking, spoken};
use speakmux_core::config::{ChainKind, Strategy};
use speakmux_core::routing::chain::{ModelInfo, Provider, Providers};
use speakmux_core::routing::limits::Limits;
use speakmux_core::speech::{
    AudioFormat, Credential, ProviderContext, ProviderError, Speech, TtsProvider, TtsRequest,
    Voice, http_client, join,
};
use speakmux_providers::groq;
use speakmux_server::{ConfigFile, app, check};
use wiremock::MockServer;

/// The gateway of [`gateway`] over `provider`, its providers changed by
/// `change` before it is ready.
async fn start_with(provider: &MockServer, change: impl FnOnce(Providers) -> Providers) -> Running {
    start_text(&gateway(&provider.uri(), 1_048_576, ""), change).await
}

/// The gateway of `text`, its providers changed by `change` before it is
/// ready.
async fn start_text(text: &str, change: impl FnOnce(Providers) -> Providers) -> Running {
    let file = ConfigFile {
        text,
        name: "config.toml",
    };
    let state = check(file, &secrets())
        .unwrap()
        .with_providers(change)
        .ready()
        .await
        .unwrap();
    Running::serve(&state, app(state.clone())).await
}

async fn start(provider: &MockServer) -> Running {
    start_with(provider, |providers| providers).await
}

#[tokio::test]
async fn the_recorded_wav_comes_back_with_its_media_type_and_the_routing_headers() {
    let provider = speaking(Duration::ZERO).await;
    let gateway = start(&provider).await;

    let response = say(
        &gateway,
        &json!({ "model": "speak", "input": "Hello there.", "voice": "troy",
                 "response_format": "wav" }),
    )
    .await;

    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(header(&response, "content-type").unwrap(), "audio/wav");
    assert_eq!(
        header(&response, "x-speakmux-attempts").unwrap(),
        "local/voice-model ok"
    );
    assert_eq!(header(&response, "x-speakmux-provider").unwrap(), "local");
    assert_eq!(
        header(&response, "x-speakmux-model").unwrap(),
        "voice-model"
    );
    let latency = header(&response, "x-speakmux-latency-ms").unwrap();
    assert!(latency.parse::<u64>().is_ok(), "{latency}");
    assert_eq!(response.bytes().await.unwrap().to_vec(), recorded_audio());
    let sent = spoken(&provider).await;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["model"], "voice-model");
    assert_eq!(sent[0]["input"], "Hello there.");
    assert_eq!(sent[0]["response_format"], "wav");
    gateway.stop().await.unwrap();
}

/// Without `response_format` the format is `default_speech_format`.
#[tokio::test]
async fn an_absent_format_is_the_default_speech_format() {
    let provider = speaking(Duration::ZERO).await;
    let gateway = start(&provider).await;
    let body = json!({ "model": "speak", "input": "Hi.", "voice": "troy" });

    let response = say(&gateway, &body).await;
    assert_eq!(header(&response, "content-type").unwrap(), "audio/wav");
    gateway.stop().await.unwrap();

    let flac = gateway_with_format(&provider, "flac").await;
    let response = say(&flac, &body).await;
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(header(&response, "content-type").unwrap(), "audio/flac");
    let sent = spoken(&provider).await;
    assert_eq!(sent[0]["response_format"], "wav");
    assert_eq!(sent[1]["response_format"], "flac");
    flac.stop().await.unwrap();
}

/// A gateway over `provider` whose `default_speech_format` is `format`.
async fn gateway_with_format(provider: &MockServer, format: &str) -> Running {
    let text = gateway(&provider.uri(), 1_048_576, "").replacen(
        "[server]\n",
        &format!("[server]\ndefault_speech_format = \"{format}\"\n"),
        1,
    );
    Running::start_with(&text, &secrets()).await
}

/// `voice` and `speed` go to the provider as sent, and `pcm` is asked for
/// by its name.
#[tokio::test]
async fn voice_speed_and_format_are_passed_on() {
    let provider = speaking(Duration::ZERO).await;
    let gateway = start(&provider).await;

    let response = say(
        &gateway,
        &json!({ "model": "local/voice-model", "input": "Hi.", "voice": "autumn",
                 "speed": 1.5, "response_format": "pcm" }),
    )
    .await;

    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(header(&response, "content-type").unwrap(), "audio/pcm");
    let sent = spoken(&provider).await;
    assert_eq!(sent[0]["voice"], "autumn");
    assert_eq!(sent[0]["speed"], 1.5);
    assert_eq!(sent[0]["response_format"], "pcm");
    gateway.stop().await.unwrap();
}

/// A custom voice as the OpenAI API writes it, `{"id": ...}`, is passed on
/// as its id, whatever else the object holds.
#[tokio::test]
async fn a_voice_object_is_passed_on_as_its_id() {
    let provider = speaking(Duration::ZERO).await;
    let gateway = start(&provider).await;

    for voice in [
        json!({ "id": "voice_1234" }),
        json!({ "id": "voice_1234", "name": "troy", "more": { "id": 7 } }),
    ] {
        let body = json!({ "model": "speak", "input": "Hi.", "voice": voice });
        let response = say(&gateway, &body).await;
        assert_eq!(response.status().as_u16(), 200, "{body}");
    }

    let sent = spoken(&provider).await;
    let voices: Vec<&serde_json::Value> = sent.iter().map(|body| &body["voice"]).collect();
    assert_eq!(voices, ["voice_1234", "voice_1234"]);
    gateway.stop().await.unwrap();
}

/// The gateway of [`gateway`] with Groq's adapter, sending to `provider`, as
/// its entry `local`.
async fn start_groq(provider: &MockServer) -> Running {
    start_groq_text(provider, &gateway(&provider.uri(), 1_048_576, "")).await
}

/// [`start_groq`] with `model` as a text-to-speech model of the entry.
async fn start_groq_model(provider: &MockServer, model: &str) -> Running {
    let text = gateway(&provider.uri(), 1_048_576, "");
    let with_model = text.replace("tts_models = [", &format!("tts_models = [\"{model}\", "));
    assert_ne!(text, with_model);
    start_groq_text(provider, &with_model).await
}

async fn start_groq_text(provider: &MockServer, text: &str) -> Running {
    let base_url = reqwest::Url::parse(&format!("{}/v1", provider.uri())).unwrap();
    let context = ProviderContext::new(http_client().unwrap(), Credential::new("zq-key".into()));
    let adapter = Arc::new(groq::provider_at(base_url, context));
    let groq = Provider {
        stt: Some(adapter.clone()),
        tts: Some(adapter),
    };
    start_text(text, |providers| {
        providers.with("local", Strategy::Ordered, vec![groq])
    })
    .await
}

/// `instructions` go to an `openai_compatible` target as sent, and the
/// answer names nothing ignored.
#[tokio::test]
async fn instructions_are_passed_on_to_a_target_that_takes_them() {
    let provider = speaking(Duration::ZERO).await;
    let gateway = start(&provider).await;

    let response = say(
        &gateway,
        &json!({ "model": "speak", "input": "Hi.", "voice": "troy",
                 "instructions": "Speak softly." }),
    )
    .await;

    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(header(&response, "x-speakmux-ignored"), None);
    assert_eq!(spoken(&provider).await[0]["instructions"], "Speak softly.");
    gateway.stop().await.unwrap();
}

/// A target that cannot use instructions, here Groq's adapter, is not sent
/// them; the request is still answered, and the answer says they were
/// ignored. Without instructions nothing is said.
#[tokio::test]
async fn instructions_a_target_cannot_use_are_ignored_and_the_answer_says_so() {
    let provider = speaking(Duration::ZERO).await;
    let gateway = start_groq(&provider).await;
    let body = json!({ "model": "speak", "input": "Hi.", "voice": "troy",
                       "instructions": "Speak softly." });

    let ignoring = say(&gateway, &body).await;
    let plain = say(
        &gateway,
        &json!({ "model": "speak", "input": "Hi.", "voice": "troy" }),
    )
    .await;

    assert_eq!(ignoring.status().as_u16(), 200);
    assert_eq!(
        header(&ignoring, "x-speakmux-ignored").as_deref(),
        Some("instructions")
    );
    assert_eq!(ignoring.bytes().await.unwrap().to_vec(), recorded_audio());
    assert_eq!(plain.status().as_u16(), 200);
    assert_eq!(header(&plain, "x-speakmux-ignored"), None);
    let sent = spoken(&provider).await;
    assert_eq!(sent.len(), 2);
    assert!(sent[0].get("instructions").is_none(), "{}", sent[0]);
    gateway.stop().await.unwrap();
}

/// Neither adapter has a place for `language` in its request: the answer
/// names it as ignored, after `instructions` when both are. An empty one
/// counts as not sent.
#[tokio::test]
async fn a_language_the_adapter_does_not_use_is_named_as_ignored() {
    let provider = speaking(Duration::ZERO).await;
    let both = Some("instructions, language");
    let cases = [
        (start(&provider).await, Some("language")),
        (start_groq(&provider).await, both),
    ];

    for (gateway, with_instructions) in cases {
        for (language, instructions, expected) in [
            ("en", "", Some("language")),
            ("en", "Speak softly.", with_instructions),
            ("", "", None),
        ] {
            let body = json!({ "model": "speak", "input": "Hi.", "voice": "troy",
                               "language": language, "instructions": instructions });
            let response = say(&gateway, &body).await;
            assert_eq!(response.status().as_u16(), 200);
            let ignored = header(&response, "x-speakmux-ignored");
            assert_eq!(ignored.as_deref(), expected, "{body}");
        }
        gateway.stop().await.unwrap();
    }
    for sent in spoken(&provider).await {
        assert!(sent.get("language").is_none(), "{sent}");
    }
}

/// A voice the target does not list is named as the field at fault, with
/// the place that lists the voices; the voice itself is not repeated. A
/// speed the target does not have has the same code and names no field.
#[tokio::test]
async fn a_voice_the_model_does_not_offer_is_named_as_the_field_at_fault() {
    let provider = speaking(Duration::ZERO).await;
    let model = "canopylabs/orpheus-v1-english";
    let adapter = start_groq_model(&provider, model).await;
    let name = format!("local/{model}");
    let unknown_voice = json!({ "model": name, "input": "Hi.", "voice": "zq-nobody" });
    let with_speed = json!({ "model": name, "input": "Hi.", "voice": "troy", "speed": 2.0 });

    let voice = say(&adapter, &unknown_voice).await;
    let voice = error_answer(voice, 400, "unsupported_capability").await;
    let speed = say(&adapter, &with_speed).await;
    let speed = error_answer(speed, 400, "unsupported_capability").await;

    assert_eq!(voice["error"]["param"], "voice");
    assert_eq!(
        voice["error"]["message"],
        "the voice is not offered by this model; `GET /v1/audio/voices` lists the voices"
    );
    assert_eq!(speed["error"]["param"], Value::Null);
    assert_eq!(
        speed["error"]["message"],
        "this provider does not support a speaking speed other than 1.0"
    );
    assert!(spoken(&provider).await.is_empty());
    adapter.stop().await.unwrap();
}

/// A text-to-speech provider that keeps every request it is sent.
#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<TtsRequest>>>);

#[async_trait]
impl TtsProvider for Heard {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        let format = request.format;
        self.0.lock().unwrap().push(request);
        Ok(Speech {
            provider_requests: Vec::new(),
            audio: recorded_audio().into(),
            format,
            ignored: Vec::new(),
            tokens: None,
        })
    }

    async fn voices(&self, _model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(Vec::new())
    }
}

/// `language`, a field of the gateway, and `instructions` reach the
/// provider with the others; unknown fields are skipped.
#[tokio::test]
async fn the_gateway_field_language_is_passed_on() {
    let provider = MockServer::start().await;
    let heard = Heard::default();
    let adapter = Provider {
        stt: None,
        tts: Some(Arc::new(heard.clone())),
    };
    let entry = format!(
        "[providers.heard]\nkind = \"openai_compatible\"\nbase_url = \"{}/v1\"\n\
         credentials = [\"env:{PROVIDER_VARIABLE}\"]\ntts_models = [\"v\"]\n",
        provider.uri()
    );
    let text = gateway(&provider.uri(), 1_048_576, &entry);
    let gateway = start_text(&text, |providers| {
        providers.with("heard", Strategy::Ordered, vec![adapter])
    })
    .await;

    let response = say(
        &gateway,
        &json!({ "model": "heard/v", "input": "Namaste.", "voice": "troy", "language": "hi",
                 "speed": 0.5, "instructions": "Speak softly.", "zq_unknown": [1, 2],
                 "stream_format": "audio" }),
    )
    .await;

    assert_eq!(response.status().as_u16(), 200);
    let heard = heard.0.lock().unwrap().clone();
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].language.as_deref(), Some("hi"));
    assert_eq!(heard[0].voice, "troy");
    assert_eq!(heard[0].speed, Some(0.5));
    assert_eq!(heard[0].input, "Namaste.");
    assert_eq!(heard[0].format, AudioFormat::Wav);
    assert_eq!(heard[0].instructions.as_deref(), Some("Speak softly."));
    gateway.stop().await.unwrap();
}

/// Text over the target's `max_chars` is spoken in pieces, one call each,
/// and the answer is their audio joined. The latency header is the time of
/// the pieces added up, so at least three delays.
#[tokio::test]
async fn long_text_is_spoken_in_pieces_and_joined() {
    let delay = Duration::from_millis(150);
    let provider = speaking(delay).await;
    let limited = ModelInfo {
        id: "voice-model".to_owned(),
        kind: ChainKind::Tts,
        limits: Limits {
            max_chars: Some(10),
            ..Limits::default()
        },
    };
    let gateway = start_with(&provider, |providers| {
        providers.with_model("local", limited)
    })
    .await;
    let three = "Aaaa bbbb. Cccc dddd. Eeee ffff.";

    let response = say(
        &gateway,
        &json!({ "model": "speak", "input": three, "voice": "troy" }),
    )
    .await;

    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(
        header(&response, "x-speakmux-attempts").unwrap(),
        "local/voice-model ok x3"
    );
    let latency: u128 = header(&response, "x-speakmux-latency-ms")
        .unwrap()
        .parse()
        .unwrap();
    assert!(latency >= 3 * delay.as_millis(), "{latency}");
    let piece = Speech {
        provider_requests: Vec::new(),
        audio: recorded_audio().into(),
        format: AudioFormat::Wav,
        ignored: Vec::new(),
        tokens: None,
    };
    let joined = join(&[piece.clone(), piece.clone(), piece]).unwrap();
    assert_eq!(response.bytes().await.unwrap(), joined.audio);
    let inputs: Vec<Value> = spoken(&provider)
        .await
        .iter()
        .map(|body| body["input"].clone())
        .collect();
    assert_eq!(inputs, ["Aaaa bbbb.", "Cccc dddd.", "Eeee ffff."]);
    gateway.stop().await.unwrap();
}

/// A speech-to-text chain gets 400 `chain_kind_mismatch`; a model served
/// only for speech to text, and a name the gateway does not know, get 404
/// `model_not_found`. No provider is called.
#[tokio::test]
async fn a_model_the_endpoint_may_not_name_calls_nothing() {
    let provider = speaking(Duration::ZERO).await;
    let gateway = start(&provider).await;
    let cases = [
        ("listen", 400, "chain_kind_mismatch"),
        ("local/whisper-large-v3", 404, "model_not_found"),
        ("zq-nothing", 404, "model_not_found"),
        ("local/zq-model", 404, "model_not_found"),
    ];

    for (model, status, code) in cases {
        let body = json!({ "model": model, "input": "Hi.", "voice": "troy" });
        let response = say(&gateway, &body).await;
        assert_eq!(header(&response, "x-speakmux-attempts").unwrap(), "");
        let answer = error_answer(response, status, code).await;
        assert_eq!(answer["error"]["param"], "model", "{model}");
        assert!(!answer.to_string().contains("zq-"), "{answer}");
    }
    assert!(spoken(&provider).await.is_empty());
    gateway.stop().await.unwrap();
}
