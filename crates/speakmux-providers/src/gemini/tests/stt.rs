//! Transcription: the request the adapter sends, and what it refuses before
//! sending.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use serde_json::{Value, json};
use speakmux_core::speech::{
    AudioFormat, AudioInput, Credential, ErrorKind, ProviderContext, SttDetail, SttProvider,
    SttRequest, Word, http_client,
};
use speakmux_core::testkit::{replay, silent, test_context};
use url::Url;
use wiremock::matchers::{body_json, header, method, path, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::super::stt::{body_of, capacity_for};
use super::super::{BASE_URL, provider_at};
use super::{MODEL, WAV, json_answer, provider, stt_request, transcribed};

/// The JSON body the adapter sends for `request`, when the answer is a
/// transcription.
async fn sent(request: SttRequest) -> Value {
    let server = replay(&json_answer(200, &transcribed())).await;
    provider(&server).transcribe(request).await.unwrap();
    serde_json::from_slice(&server.last_request().unwrap().body).unwrap()
}

/// The audio part of a body with the clip [`WAV`].
fn wav_part() -> Value {
    json!([{ "type": "audio", "data": STANDARD.encode(WAV), "mime_type": "audio/wav" }])
}

/// The body of a request for `MODEL` with the clip [`WAV`] and `config` as
/// its `transcription_config`.
fn configured(config: &Value) -> Value {
    json!({
        "model": MODEL,
        "store": false,
        "input": wav_part(),
        "generation_config": { "transcription_config": config },
    })
}

#[test]
fn the_base_url_is_a_url_and_the_provider_builds() {
    assert_eq!(Url::parse(BASE_URL).unwrap().as_str(), BASE_URL);
    assert!(super::super::provider(test_context()).is_ok());
}

#[tokio::test]
async fn a_plain_transcription_sends_the_clip_inline_and_asks_google_not_to_store_it() {
    let server = replay(&json_answer(200, &transcribed())).await;

    let transcript = provider(&server).transcribe(stt_request()).await.unwrap();

    let seen = server.last_request().unwrap();
    assert_eq!(seen.method, "POST");
    assert_eq!(seen.path, "/v1/interactions");
    assert_eq!(seen.query, None);
    assert!(seen.header_names.contains(&"x-goog-api-key".to_owned()));
    assert!(!seen.header_names.contains(&"authorization".to_owned()));
    let body: Value = serde_json::from_slice(&seen.body).unwrap();
    assert_eq!(
        body,
        json!({ "model": MODEL, "store": false, "input": wav_part() })
    );
    assert_eq!(transcript.text, "Hello world");
    assert_eq!(transcript.language, None);
    assert_eq!(transcript.duration_seconds, None);
    assert_eq!(transcript.confidence, None);
    assert!(transcript.segments.is_empty());
    assert!(transcript.words.is_empty());
}

#[tokio::test]
async fn the_key_goes_in_its_header_and_never_in_the_url() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/interactions"))
        .and(header("x-goog-api-key", "key-abc.123_XYZ"))
        .and(header("content-type", "application/json"))
        .and(body_json(
            json!({ "model": MODEL, "store": false, "input": wav_part() }),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(transcribed()))
        .expect(1)
        .mount(&server)
        .await;
    let context = ProviderContext::new(
        http_client().unwrap(),
        Credential::new("key-abc.123_XYZ".to_owned()),
    );
    let base_url = Url::parse(&format!("{}/v1beta", server.uri())).unwrap();

    let transcript = provider_at(base_url, context)
        .transcribe(stt_request())
        .await
        .unwrap();

    assert_eq!(transcript.text, "Hello world");
    let received = server.received_requests().await.unwrap();
    let url = received[0].url.as_str();
    assert!(!url.contains("key"), "{url}");
    assert_eq!(received[0].url.query(), None);
}

#[tokio::test]
async fn an_empty_key_is_refused_and_nothing_is_sent() {
    let server = silent().await;
    let context = ProviderContext::new(http_client().unwrap(), Credential::new(String::new()));

    let error = provider_at(server.url(), context)
        .transcribe(stt_request())
        .await
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::Auth);
    assert!(server.last_request().is_none());
}

#[tokio::test]
async fn a_language_is_sent_unchanged_and_returned() {
    let server = replay(&json_answer(200, &transcribed())).await;
    let request = SttRequest {
        language: Some("hi".into()),
        ..stt_request()
    };

    let transcript = provider(&server).transcribe(request).await.unwrap();

    let body: Value = serde_json::from_slice(&server.last_request().unwrap().body).unwrap();
    assert_eq!(body, configured(&json!({ "language_codes": ["hi"] })));
    assert_eq!(transcript.language.as_deref(), Some("hi"));
}

#[tokio::test]
async fn an_empty_or_blank_language_asks_gemini_to_find_it() {
    for blank in ["", "  "] {
        let request = SttRequest {
            language: Some(blank.into()),
            ..stt_request()
        };

        let body = sent(request).await;

        assert_eq!(body.get("generation_config"), None, "`{blank}`");
    }
}

#[tokio::test]
async fn a_prompt_becomes_the_custom_vocabulary_one_term_per_part() {
    let request = SttRequest {
        prompt: Some("Priya Deshmukh, Ahmedabad\n".into()),
        ..stt_request()
    };

    let body = sent(request).await;

    assert_eq!(
        body,
        configured(&json!({ "custom_vocabulary": ["Priya Deshmukh", "Ahmedabad"] }))
    );
}

#[tokio::test]
async fn a_prompt_without_terms_sends_no_configuration() {
    let request = SttRequest {
        prompt: Some(" , \n".into()),
        ..stt_request()
    };

    assert_eq!(sent(request).await.get("generation_config"), None);
}

#[tokio::test]
async fn words_are_asked_for_inside_mode_as_the_guide_shows_and_read_from_the_annotations() {
    let server = replay(&json_answer(200, &transcribed())).await;
    let request = SttRequest {
        language: Some("en".into()),
        detail: SttDetail::Words,
        ..stt_request()
    };

    let transcript = provider(&server).transcribe(request).await.unwrap();

    let body: Value = serde_json::from_slice(&server.last_request().unwrap().body).unwrap();
    let mode = json!({ "type": "verbatim", "timestamp_granularities": ["word"] });
    assert_eq!(
        body,
        configured(&json!({ "language_codes": ["en"], "mode": mode }))
    );
    assert_eq!(
        transcript.words,
        [
            Word {
                word: "Hello".into(),
                start: 0.1,
                end: 0.4,
            },
            Word {
                word: "world".into(),
                start: 0.4,
                end: 0.9,
            },
        ]
    );
}

#[tokio::test]
async fn segments_and_a_prompt_with_word_timings_are_refused_and_nothing_is_sent() {
    let refused = [
        SttRequest {
            detail: SttDetail::Segments,
            ..stt_request()
        },
        SttRequest {
            detail: SttDetail::WordsAndSegments,
            ..stt_request()
        },
        SttRequest {
            detail: SttDetail::Words,
            prompt: Some("Deshmukh".into()),
            ..stt_request()
        },
    ];
    for request in refused {
        let server = silent().await;

        let error = provider(&server).transcribe(request).await.unwrap_err();

        assert_eq!(error.kind(), ErrorKind::UnsupportedCapability);
        assert!(error.refusal().is_some());
        assert!(server.last_request().is_none());
    }
}

#[tokio::test]
async fn word_timings_with_a_prompt_of_no_terms_are_sent() {
    let request = SttRequest {
        detail: SttDetail::Words,
        prompt: Some(",".into()),
        ..stt_request()
    };

    let body = sent(request).await;

    assert!(
        body.pointer("/generation_config/transcription_config/mode")
            .is_some()
    );
    assert_eq!(
        body.pointer("/generation_config/transcription_config/custom_vocabulary"),
        None
    );
}

#[tokio::test]
async fn a_clip_of_raw_pcm_is_refused_and_nothing_is_sent() {
    let server = silent().await;
    let request = SttRequest {
        audio: AudioInput {
            bytes: Bytes::from_static(&[0, 1, 2, 3]),
            format: AudioFormat::Pcm16 {
                sample_rate: 16_000,
            },
        },
        ..stt_request()
    };

    let error = provider(&server).transcribe(request).await.unwrap_err();

    assert_eq!(error.kind(), ErrorKind::UnsupportedFormat);
    assert!(server.last_request().is_none());
}

#[tokio::test]
async fn each_container_is_sent_with_the_media_type_google_lists() {
    let formats = [
        (AudioFormat::Wav, "audio/wav"),
        (AudioFormat::Mp3, "audio/mp3"),
        (AudioFormat::Flac, "audio/flac"),
        (AudioFormat::Ogg, "audio/ogg"),
        (AudioFormat::Opus, "audio/opus"),
        (AudioFormat::Webm, "audio/webm"),
        (AudioFormat::M4a, "audio/m4a"),
    ];
    for (format, mime_type) in formats {
        let request = SttRequest {
            audio: AudioInput {
                bytes: Bytes::from_static(WAV),
                format,
            },
            ..stt_request()
        };

        let body = sent(request).await;

        assert_eq!(body["input"][0]["mime_type"], mime_type, "{format:?}");
    }
}

/// Every byte value, so a wrong alphabet or a lost byte would show.
fn every_byte(repeat: usize) -> Bytes {
    let pattern: Vec<u8> = (0..=u8::MAX).collect();
    Bytes::from(pattern.repeat(repeat))
}

#[tokio::test]
async fn the_clip_decodes_back_to_the_same_bytes() {
    let clip = every_byte(3);
    let request = SttRequest {
        audio: AudioInput {
            bytes: clip.clone(),
            format: AudioFormat::Wav,
        },
        ..stt_request()
    };

    let body = sent(request).await;

    let data = body["input"][0]["data"].as_str().unwrap();
    assert_eq!(STANDARD.decode(data).unwrap(), clip);
}

/// A large clip is written into a buffer that is large enough from the
/// start: its base64 is written once, and the buffer is never copied to grow.
#[test]
fn a_large_clip_is_written_once_into_a_buffer_that_does_not_grow() {
    let worst_prompt = "\u{1}".repeat(300) + ", " + &"\"".repeat(200);
    let request = SttRequest {
        audio: AudioInput {
            bytes: every_byte(16 * 1024),
            format: AudioFormat::Wav,
        },
        language: Some("\u{2}".repeat(35)),
        prompt: Some(worst_prompt),
        ..stt_request()
    };

    let body = body_of(&request).unwrap();

    assert_eq!(body.capacity(), capacity_for(&request));
    assert!(body.len() > 4 * 1024 * 1024 * 4 / 3);
    let parsed: Value = serde_json::from_slice(&body).unwrap();
    let data = parsed["input"][0]["data"].as_str().unwrap();
    assert_eq!(STANDARD.decode(data).unwrap(), request.audio.bytes);
}

/// A key check against a fake Gemini that answers the list of models
/// with `status`.
async fn key_check(
    status: u16,
) -> Result<speakmux_core::speech::KeyCheck, speakmux_core::speech::ProviderError> {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1beta/models"))
        .and(header("x-goog-api-key", "key-abc.123_XYZ"))
        .respond_with(ResponseTemplate::new(status).set_body_json(json!({ "models": [] })))
        .expect(1)
        .mount(&server)
        .await;
    let context = ProviderContext::new(
        http_client().unwrap(),
        Credential::new("key-abc.123_XYZ".to_owned()),
    );
    let base_url = Url::parse(&format!("{}/v1beta", server.uri())).unwrap();
    let checked = provider_at(base_url, context).check_key().await;
    let seen = &server.received_requests().await.unwrap()[0];
    assert!(
        !seen.url.as_str().contains("key-abc"),
        "the key stays out of the address"
    );
    assert_eq!(seen.url.query(), Some("pageSize=1000"));
    checked
}

#[tokio::test]
async fn the_key_check_reads_the_list_of_models_with_the_key_in_a_header() {
    let checked = key_check(200).await.unwrap();
    assert_eq!(checked.models, Some(Vec::new()));
}

/// A fake Gemini that lists models in two pages, the second one only for
/// the token of the first; `second` is the status of the second page.
async fn two_pages(second: u16) -> speakmux_core::speech::KeyCheck {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1beta/models"))
        .and(query_param("pageToken", "next-1"))
        .respond_with(ResponseTemplate::new(second).set_body_json(json!({
            "models": [{ "name": "models/gemini-3.8-flash-tts", "supportedGenerationMethods": [] }]
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1beta/models"))
        .and(query_param_is_missing("pageToken"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "models": [
                { "name": "models/gemini-3.5-transcribe", "baseModelId": "gemini-3.5-transcribe" },
                { "name": "models/gemini-3.5-flash" }
            ],
            "nextPageToken": "next-1"
        })))
        .expect(1)
        .mount(&server)
        .await;
    let context = ProviderContext::new(
        http_client().unwrap(),
        Credential::new("key-abc.123_XYZ".to_owned()),
    );
    let base_url = Url::parse(&format!("{}/v1beta", server.uri())).unwrap();
    provider_at(base_url, context).check_key().await.unwrap()
}

#[tokio::test]
async fn the_key_check_reads_every_page_of_the_list_without_the_prefix() {
    let ids: Vec<String> = two_pages(200)
        .await
        .models
        .unwrap()
        .into_iter()
        .map(|model| {
            assert_eq!(model.side, None);
            model.id
        })
        .collect();
    assert_eq!(
        ids,
        [
            "gemini-3.5-flash",
            "gemini-3.5-transcribe",
            "gemini-3.8-flash-tts"
        ]
    );
}

#[tokio::test]
async fn a_later_page_that_fails_leaves_the_key_working_without_a_list() {
    assert_eq!(two_pages(500).await.models, None);
}

#[tokio::test]
async fn an_answer_that_is_no_list_leaves_the_key_working_without_a_list() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1beta/models"))
        .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
        .mount(&server)
        .await;
    let context = ProviderContext::new(
        http_client().unwrap(),
        Credential::new("key-abc.123_XYZ".to_owned()),
    );
    let base_url = Url::parse(&format!("{}/v1beta", server.uri())).unwrap();
    let checked = provider_at(base_url, context).check_key().await.unwrap();
    assert_eq!(checked.models, None);
}

#[tokio::test]
async fn a_rejected_key_fails_the_check_as_a_key_error() {
    for status in [401, 403] {
        let error = key_check(status).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Auth, "{status}");
    }
}
