//! Speech: the request the adapter sends, what it refuses before sending,
//! and the answers it does not take.

use serde_json::json;
use speakmux_core::speech::{
    AudioFormat, Credential, ErrorKind, ProviderContext, Refusal, TtsField, TtsProvider,
    TtsRequest, http_client,
};
use speakmux_core::testkit::{replay, silent};
use url::Url;
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::super::provider_at;
use super::{WAV, answer, json_answer, pairs, provider, tts_request};

/// Raw PCM samples, which do not start as a WAV file does.
const PCM: &[u8] = &[0, 0, 1, 0, 2, 0, 3, 0];

/// The query pairs sent for `request`, whose answer is `audio`.
async fn sent(request: TtsRequest, audio: &[u8]) -> Vec<(String, String)> {
    let server = replay(&answer(200, &[("content-type", "audio/x")], audio)).await;
    provider(&server).synthesize(request).await.unwrap();
    let seen = server.last_request().unwrap();
    let mut fields = seen.fields();
    fields.retain(|(name, _)| name != "text");
    fields
}

/// A format, audio in it, and the query pairs that ask for it.
type FormatCase = (
    AudioFormat,
    &'static [u8],
    Vec<(&'static str, &'static str)>,
);

fn speaking(format: AudioFormat) -> TtsRequest {
    TtsRequest {
        format,
        ..tts_request()
    }
}

#[tokio::test]
async fn wav_is_asked_as_linear16_in_a_wav_container_with_the_text_as_json() {
    let server = replay(&answer(200, &[("content-type", "audio/wav")], WAV)).await;

    let speech = provider(&server).synthesize(tts_request()).await.unwrap();

    let seen = server.last_request().unwrap();
    assert_eq!(seen.method, "POST");
    assert_eq!(seen.path, "/v1/speak");
    assert_eq!(
        seen.query.as_deref(),
        Some("model=aura-2-thalia-en&encoding=linear16&container=wav")
    );
    let body: serde_json::Value = serde_json::from_slice(&seen.body).unwrap();
    assert_eq!(body, json!({ "text": "Hello there." }));
    assert_eq!(speech.audio.as_ref(), WAV);
    assert_eq!(speech.format, AudioFormat::Wav);
    assert!(speech.ignored.is_empty());
}

#[tokio::test]
async fn the_key_goes_as_a_token_and_the_body_as_json() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/speak"))
        .and(header("authorization", "Token key-abc.123_XYZ"))
        .and(header("content-type", "application/json"))
        .and(query_param("model", "aura-2-thalia-en"))
        .and(body_json(json!({ "text": "Hello there." })))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(WAV))
        .expect(1)
        .mount(&server)
        .await;
    let context = ProviderContext::new(
        http_client().unwrap(),
        Credential::new("key-abc.123_XYZ".to_owned()),
    );
    let base_url = Url::parse(&format!("{}/v1/", server.uri())).unwrap();

    let speech = provider_at(base_url, context)
        .synthesize(tts_request())
        .await;

    assert_eq!(speech.unwrap().audio.as_ref(), WAV);
}

/// Checks that each format of `cases` is asked for with its query pairs,
/// and that the audio of the answer is the speech, in that format.
async fn asks_each(cases: Vec<FormatCase>) {
    for (format, audio, expected) in cases {
        let server = replay(&answer(200, &[("content-type", "audio/x")], audio)).await;

        let speech = provider(&server)
            .synthesize(speaking(format))
            .await
            .unwrap();

        assert_eq!(
            server.last_request().unwrap().fields()[..expected.len()],
            pairs(&expected)
        );
        assert_eq!(speech.format, format);
        assert_eq!(speech.audio.as_ref(), audio);
    }
}

#[tokio::test]
async fn pcm_is_asked_as_headerless_linear16_at_its_rate() {
    let pcm_at = |sample_rate: u32, rate: &'static str| -> FormatCase {
        (
            AudioFormat::Pcm16 { sample_rate },
            PCM,
            vec![
                ("model", "aura-2-thalia-en"),
                ("encoding", "linear16"),
                ("container", "none"),
                ("sample_rate", rate),
            ],
        )
    };
    asks_each(vec![pcm_at(16_000, "16000"), pcm_at(24_000, "24000")]).await;
}

#[tokio::test]
async fn each_encoded_format_is_asked_as_deepgram_names_it() {
    let model = ("model", "aura-2-thalia-en");
    asks_each(vec![
        (AudioFormat::Mp3, b"ID3", vec![model, ("encoding", "mp3")]),
        (
            AudioFormat::Opus,
            b"OggS",
            vec![model, ("encoding", "opus")],
        ),
        (
            AudioFormat::Flac,
            b"fLaC",
            vec![model, ("encoding", "flac")],
        ),
    ])
    .await;
}

#[tokio::test]
async fn a_speed_within_range_is_sent_and_one_is_not() {
    for (speed, expected) in [(1.25, Some("1.25")), (0.7, Some("0.7")), (1.5, Some("1.5"))] {
        let request = TtsRequest {
            speed: Some(speed),
            ..tts_request()
        };
        let fields = sent(request, WAV).await;
        let found = fields.iter().find(|(name, _)| name == "speed");
        assert_eq!(found.map(|(_, value)| value.as_str()), expected, "{speed}");
    }
    let normal = TtsRequest {
        speed: Some(1.0),
        ..tts_request()
    };
    assert!(
        !sent(normal, WAV)
            .await
            .iter()
            .any(|(name, _)| name == "speed")
    );
}

#[tokio::test]
async fn refused_requests_send_nothing() {
    let unknown_voice = TtsRequest {
        voice: "nobody-en".into(),
        ..tts_request()
    };
    let wrong_case = TtsRequest {
        voice: "Thalia-en".into(),
        ..tts_request()
    };
    let at_speed = |speed: f32| TtsRequest {
        speed: Some(speed),
        ..tts_request()
    };
    let pcm_at = |sample_rate| speaking(AudioFormat::Pcm16 { sample_rate });
    let cases = [
        (unknown_voice, ErrorKind::UnsupportedCapability),
        (wrong_case, ErrorKind::UnsupportedCapability),
        (at_speed(0.5), ErrorKind::UnsupportedCapability),
        (at_speed(2.0), ErrorKind::UnsupportedCapability),
        (at_speed(f32::NAN), ErrorKind::UnsupportedCapability),
        (speaking(AudioFormat::Ogg), ErrorKind::UnsupportedCapability),
        (
            speaking(AudioFormat::Webm),
            ErrorKind::UnsupportedCapability,
        ),
        (speaking(AudioFormat::M4a), ErrorKind::UnsupportedCapability),
        (pcm_at(22_050), ErrorKind::UnsupportedFormat),
        (pcm_at(44_100), ErrorKind::UnsupportedFormat),
    ];
    for (request, kind) in cases {
        let server = silent().await;
        let shown = format!("{request:?}");

        let error = provider(&server).synthesize(request).await.unwrap_err();

        assert_eq!(error.kind(), kind, "{shown}");
        assert!(error.refusal().is_some(), "{shown}");
        assert!(server.last_request().is_none(), "{shown}");
    }
}

#[tokio::test]
async fn a_voice_not_in_the_table_is_refused_as_unknown() {
    let server = silent().await;
    let request = TtsRequest {
        voice: "thalia-es".into(),
        ..tts_request()
    };

    let error = provider(&server).synthesize(request).await.unwrap_err();

    assert_eq!(error.refusal(), Some(Refusal::UnknownVoice));
}

#[tokio::test]
async fn a_model_without_a_table_takes_any_voice_joined_to_it() {
    let request = TtsRequest {
        model: "aura".into(),
        voice: "asteria-en".into(),
        ..tts_request()
    };

    let fields = sent(request, WAV).await;

    assert_eq!(fields[0], ("model".into(), "aura-asteria-en".into()));
}

#[tokio::test]
async fn language_and_instructions_are_not_sent_and_are_listed_as_ignored() {
    let server = replay(&answer(200, &[("content-type", "audio/wav")], WAV)).await;
    let request = TtsRequest {
        language: Some("en".into()),
        instructions: Some("Speak warmly.".into()),
        ..tts_request()
    };

    let speech = provider(&server).synthesize(request).await.unwrap();

    let fields = server.last_request().unwrap().fields();
    assert!(
        fields
            .iter()
            .all(|(name, _)| ["model", "encoding", "container", "text"].contains(&name.as_str())),
        "{fields:?}"
    );
    assert_eq!(speech.ignored, [TtsField::Instructions, TtsField::Language]);
}

#[tokio::test]
async fn an_answer_that_is_not_the_audio_asked_for_is_an_invalid_response() {
    let pcm = AudioFormat::Pcm16 {
        sample_rate: 24_000,
    };
    let cases = [
        (
            json_answer(200, &json!({ "err_msg": "nothing" })),
            AudioFormat::Wav,
        ),
        (json_answer(200, &json!({})), AudioFormat::Mp3),
        (
            answer(200, &[("content-type", "audio/mpeg")], b""),
            AudioFormat::Mp3,
        ),
        (
            answer(200, &[("content-type", "audio/wav")], b"ID3"),
            AudioFormat::Wav,
        ),
        (answer(200, &[], WAV), pcm),
    ];
    for (recording, format) in cases {
        let server = replay(&recording).await;

        let error = provider(&server)
            .synthesize(speaking(format))
            .await
            .unwrap_err();

        assert_eq!(error.kind(), ErrorKind::InvalidResponse, "{format:?}");
        assert_eq!(error.status(), Some(200));
    }
}

#[tokio::test]
async fn text_over_the_limit_is_an_input_too_large_error() {
    let body = json!({
        "err_code": "PAYLOAD_TOO_LARGE",
        "err_msg": "Input text exceeds maximum character limit of 2000",
    });
    let server = replay(&json_answer(413, &body)).await;

    let error = provider(&server)
        .synthesize(tts_request())
        .await
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::InputTooLarge);
    assert_eq!(error.status(), Some(413));
}

#[tokio::test]
async fn speech_keeps_the_id_of_the_request_header() {
    let headers = [
        ("content-type", "audio/wav"),
        ("dg-request-id", "6f2b8d0e-0000-4000-8000-000000000003"),
    ];
    let server = replay(&answer(200, &headers, WAV)).await;

    let speech = provider(&server).synthesize(tts_request()).await.unwrap();

    assert_eq!(
        speech.provider_requests,
        ["6f2b8d0e-0000-4000-8000-000000000003"]
    );
}

#[tokio::test]
async fn speech_without_the_header_keeps_no_id() {
    let server = replay(&answer(200, &[("content-type", "audio/wav")], WAV)).await;

    let speech = provider(&server).synthesize(tts_request()).await.unwrap();

    assert!(speech.provider_requests.is_empty());
}
