//! Speech: the request the adapter sends, what it refuses before sending,
//! and the answers it does not take.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use speakmux_core::speech::{
    AudioFormat, Credential, ErrorKind, ProviderContext, Refusal, TtsField, TtsProvider,
    TtsRequest, http_client,
};
use speakmux_core::testkit::{replay, silent};
use url::Url;
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::super::provider_at;
use super::{
    LITE_SPEECH_MODEL, SPEECH_MODEL, WAV, interaction, json_answer, provider, tts_request,
};

/// Raw PCM samples, which do not start as a WAV file does.
const PCM: &[u8] = &[0, 0, 1, 0, 2, 0, 3, 0];

/// A completed interaction whose model output is `audio`, in base64.
fn spoken(audio: &[u8]) -> Value {
    interaction(&json!([
        { "type": "audio", "data": STANDARD.encode(audio), "mime_type": "audio/wav" },
    ]))
}

/// The body Google's speech page shows, for `request`'s text and voice,
/// asking for `response_format`.
fn expected(response_format: &Value) -> Value {
    json!({
        "model": SPEECH_MODEL,
        "store": false,
        "input": [{ "type": "user_input", "content": [{ "type": "text", "text": "Hello there." }] }],
        "response_format": response_format,
        "generation_config": { "speech_config": [{ "voice": "Kore" }] },
    })
}

/// The JSON body sent for `request`, whose answer holds `audio`.
async fn sent(request: TtsRequest, audio: &[u8]) -> Value {
    let server = replay(&json_answer(200, &spoken(audio))).await;
    provider(&server).synthesize(request).await.unwrap();
    serde_json::from_slice(&server.last_request().unwrap().body).unwrap()
}

fn speaking(format: AudioFormat) -> TtsRequest {
    TtsRequest {
        format,
        ..tts_request()
    }
}

#[tokio::test]
async fn wav_is_asked_for_as_google_shows_and_returned_as_wav() {
    let server = replay(&json_answer(200, &spoken(WAV))).await;

    let speech = provider(&server).synthesize(tts_request()).await.unwrap();

    let seen = server.last_request().unwrap();
    assert_eq!(seen.path, "/v1/interactions");
    assert_eq!(seen.query, None);
    let body: Value = serde_json::from_slice(&seen.body).unwrap();
    assert_eq!(
        body,
        expected(&json!({ "type": "audio", "mime_type": "audio/wav" }))
    );
    assert_eq!(speech.audio.as_ref(), WAV);
    assert_eq!(speech.format, AudioFormat::Wav);
    assert!(speech.ignored.is_empty());
}

#[tokio::test]
async fn the_key_goes_in_its_header_and_the_body_as_json() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/interactions"))
        .and(header("x-goog-api-key", "key-abc.123_XYZ"))
        .and(header("content-type", "application/json"))
        .and(body_json(expected(
            &json!({ "type": "audio", "mime_type": "audio/wav" }),
        )))
        .respond_with(ResponseTemplate::new(200).set_body_json(spoken(WAV)))
        .expect(1)
        .mount(&server)
        .await;
    let context = ProviderContext::new(
        http_client().unwrap(),
        Credential::new("key-abc.123_XYZ".to_owned()),
    );
    let base_url = Url::parse(&format!("{}/v1beta/", server.uri())).unwrap();

    let speech = provider_at(base_url, context)
        .synthesize(tts_request())
        .await
        .unwrap();

    assert_eq!(speech.audio.as_ref(), WAV);
}

#[tokio::test]
async fn pcm_is_asked_for_as_l16_with_its_rate() {
    for rate in [24_000, 16_000, 8_000] {
        let format = AudioFormat::Pcm16 { sample_rate: rate };

        let body = sent(speaking(format), PCM).await;

        let asked = json!({ "type": "audio", "mime_type": "audio/l16", "sample_rate": rate });
        assert_eq!(body, expected(&asked), "{rate}");
    }
}

#[tokio::test]
async fn a_pcm_answer_is_returned_as_it_was_decoded() {
    let server = replay(&json_answer(200, &spoken(PCM))).await;
    let format = AudioFormat::Pcm16 {
        sample_rate: 16_000,
    };

    let speech = provider(&server)
        .synthesize(speaking(format))
        .await
        .unwrap();

    assert_eq!(speech.audio.as_ref(), PCM);
    assert_eq!(speech.format, format);
}

#[tokio::test]
async fn instructions_are_sent_as_the_style_and_a_blank_one_is_not() {
    let request = TtsRequest {
        instructions: Some("whispered urgently".into()),
        ..tts_request()
    };

    let body = sent(request, WAV).await;

    let annotations = &body["input"][0]["content"][0]["annotations"];
    assert_eq!(
        annotations,
        &json!([{ "type": "speech_metadata", "style": "whispered urgently" }])
    );

    let blank = TtsRequest {
        instructions: Some("  ".into()),
        ..tts_request()
    };
    let body = sent(blank, WAV).await;
    assert_eq!(body["input"][0]["content"][0].get("annotations"), None);
}

#[tokio::test]
async fn a_language_is_not_sent_and_is_listed_as_ignored() {
    let server = replay(&json_answer(200, &spoken(WAV))).await;
    let request = TtsRequest {
        language: Some("hi".into()),
        instructions: Some("calm".into()),
        ..tts_request()
    };

    let speech = provider(&server).synthesize(request).await.unwrap();

    let body = String::from_utf8_lossy(&server.last_request().unwrap().body).into_owned();
    assert!(!body.contains("\"hi\""), "{body}");
    assert_eq!(speech.ignored, [TtsField::Language]);
}

#[tokio::test]
async fn a_speed_of_one_is_not_sent_and_any_other_is_refused_before_sending() {
    let body = sent(
        TtsRequest {
            speed: Some(1.0),
            ..tts_request()
        },
        WAV,
    )
    .await;
    assert!(!body.to_string().contains("speed"));

    for speed in [1.25, 0.5, f32::NAN] {
        let server = silent().await;
        let request = TtsRequest {
            speed: Some(speed),
            ..tts_request()
        };

        let error = provider(&server).synthesize(request).await.unwrap_err();

        assert_eq!(error.kind(), ErrorKind::UnsupportedCapability, "{speed}");
        assert!(server.last_request().is_none());
    }
}

#[tokio::test]
async fn formats_other_than_wav_and_pcm_are_refused_before_sending() {
    let refused = [
        (AudioFormat::Mp3, ErrorKind::UnsupportedCapability),
        (AudioFormat::Opus, ErrorKind::UnsupportedCapability),
        (AudioFormat::Flac, ErrorKind::UnsupportedCapability),
        (AudioFormat::Ogg, ErrorKind::UnsupportedCapability),
        (AudioFormat::Webm, ErrorKind::UnsupportedCapability),
        (AudioFormat::M4a, ErrorKind::UnsupportedCapability),
        (
            AudioFormat::Pcm16 {
                sample_rate: 22_050,
            },
            ErrorKind::UnsupportedFormat,
        ),
    ];
    for (format, kind) in refused {
        let server = silent().await;

        let error = provider(&server)
            .synthesize(speaking(format))
            .await
            .unwrap_err();

        assert_eq!(error.kind(), kind, "{format:?}");
        assert!(server.last_request().is_none(), "{format:?}");
    }
}

#[tokio::test]
async fn a_voice_not_in_the_table_is_refused_before_sending_for_either_model() {
    for model in [SPEECH_MODEL, LITE_SPEECH_MODEL] {
        for voice in ["kore", "Nova", ""] {
            let server = silent().await;
            let request = TtsRequest {
                model: model.into(),
                voice: voice.into(),
                ..tts_request()
            };

            let error = provider(&server).synthesize(request).await.unwrap_err();

            assert_eq!(
                error.refusal(),
                Some(Refusal::UnknownVoice),
                "{model} {voice}"
            );
            assert!(server.last_request().is_none());
        }
    }
}

#[tokio::test]
async fn a_model_without_a_table_takes_any_voice() {
    let request = TtsRequest {
        model: "gemini-other-tts".into(),
        voice: "Nova".into(),
        ..tts_request()
    };

    let body = sent(request, WAV).await;

    assert_eq!(
        body["generation_config"]["speech_config"][0]["voice"],
        "Nova"
    );
}

#[tokio::test]
async fn the_last_audio_part_is_the_speech() {
    let body = interaction(&json!([
        { "type": "audio", "data": STANDARD.encode(b"RIFF....WAVEfirst") },
        { "type": "text", "text": "a note" },
        { "type": "audio", "data": STANDARD.encode(WAV) },
    ]));
    let server = replay(&json_answer(200, &body)).await;

    let speech = provider(&server).synthesize(tts_request()).await.unwrap();

    assert_eq!(speech.audio.as_ref(), WAV);
}

/// What the adapter makes of the successful answer `body` to `request`.
async fn error_for(body: &Value, request: TtsRequest) -> ErrorKind {
    let server = replay(&json_answer(200, body)).await;
    let error = provider(&server).synthesize(request).await.unwrap_err();
    assert_eq!(error.status(), Some(200));
    assert!(!error.message().contains("UklGR"), "{error}");
    error.kind()
}

#[tokio::test]
async fn an_answer_without_usable_audio_is_an_invalid_response() {
    let no_audio = interaction(&json!([{ "type": "text", "text": "no" }]));
    let no_data = interaction(&json!([{ "type": "audio", "mime_type": "audio/wav" }]));
    let not_base64 = interaction(&json!([{ "type": "audio", "data": "UklGR*not base64*" }]));
    let empty = interaction(&json!([{ "type": "audio", "data": "" }]));
    for body in [no_audio, no_data, not_base64, empty] {
        let kind = error_for(&body, tts_request()).await;
        assert_eq!(kind, ErrorKind::InvalidResponse, "{body}");
    }
}

#[tokio::test]
async fn an_unfinished_interaction_is_an_upstream_error() {
    let mut body = spoken(WAV);
    body["status"] = json!("failed");

    assert_eq!(error_for(&body, tts_request()).await, ErrorKind::Upstream);
}

#[tokio::test]
async fn audio_that_is_not_the_format_asked_for_is_an_invalid_response() {
    let pcm = AudioFormat::Pcm16 {
        sample_rate: 24_000,
    };
    let cases = [
        (spoken(PCM), speaking(AudioFormat::Wav)),
        (spoken(WAV), speaking(pcm)),
    ];
    for (body, request) in cases {
        let format = request.format;
        let kind = error_for(&body, request).await;
        assert_eq!(kind, ErrorKind::InvalidResponse, "{format:?}");
    }
}
