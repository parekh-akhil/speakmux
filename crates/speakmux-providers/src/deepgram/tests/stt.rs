//! Transcription: the request the adapter sends and the answer it reads.

use bytes::Bytes;
use serde_json::{Value, json};
use speakmux_core::speech::{
    AudioFormat, AudioInput, Credential, ErrorKind, ProviderContext, Segment, SttDetail,
    SttProvider, SttRequest, Word, http_client,
};
use speakmux_core::testkit::{replay, silent, test_context};
use url::Url;
use wiremock::matchers::{body_bytes, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::super::{BASE_URL, provider_at};
use super::{WAV, json_answer, listened, pairs, provider, stt_request, with_channel};

/// The fields of the request the adapter sends for `request`, when the
/// answer is `answer`: the query pairs, since the body is the clip.
async fn sent(request: SttRequest, answer: &Value) -> Vec<(String, String)> {
    let server = replay(&json_answer(200, answer)).await;
    provider(&server).transcribe(request).await.unwrap();
    server.last_request().unwrap().fields()
}

#[test]
fn the_base_url_is_a_url_and_the_provider_builds() {
    assert_eq!(Url::parse(BASE_URL).unwrap().as_str(), BASE_URL);
    let context = test_context();
    assert!(super::super::provider(context).is_ok());
}

#[tokio::test]
async fn a_plain_transcription_sends_the_clip_as_the_body_and_the_options_in_the_query() {
    let server = replay(&json_answer(200, &listened())).await;

    let transcript = provider(&server).transcribe(stt_request()).await.unwrap();

    let seen = server.last_request().unwrap();
    assert_eq!(seen.method, "POST");
    assert_eq!(seen.path, "/v1/listen");
    assert_eq!(
        seen.query.as_deref(),
        Some("model=nova-3&smart_format=true&detect_language=true")
    );
    assert!(seen.header_names.contains(&"authorization".to_owned()));
    assert!(seen.header_names.contains(&"content-type".to_owned()));
    assert_eq!(seen.body.as_ref(), WAV);
    assert_eq!(transcript.text, "hello there");
    assert_eq!(transcript.confidence, Some(0.98));
    assert_eq!(transcript.duration_seconds, Some(2.5));
    assert_eq!(transcript.language, None);
    assert!(transcript.segments.is_empty());
    assert!(transcript.words.is_empty());
}

#[tokio::test]
async fn the_key_goes_as_a_token_and_the_clip_with_its_media_type() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/listen"))
        .and(header("authorization", "Token key-abc.123_XYZ"))
        .and(header("content-type", "audio/mpeg"))
        .and(query_param("model", "nova-3"))
        .and(body_bytes(b"ID3".to_vec()))
        .respond_with(ResponseTemplate::new(200).set_body_json(listened()))
        .expect(1)
        .mount(&server)
        .await;
    let context = ProviderContext::new(
        http_client().unwrap(),
        Credential::new("key-abc.123_XYZ".to_owned()),
    );
    let base_url = Url::parse(&format!("{}/v1/", server.uri())).unwrap();
    let request = SttRequest {
        audio: AudioInput {
            bytes: Bytes::from_static(b"ID3"),
            format: AudioFormat::Mp3,
        },
        ..stt_request()
    };

    let transcript = provider_at(base_url, context).transcribe(request).await;

    assert_eq!(transcript.unwrap().text, "hello there");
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
async fn a_language_is_sent_in_place_of_detection_and_returned_when_none_is_detected() {
    let server = replay(&json_answer(200, &listened())).await;
    let request = SttRequest {
        language: Some("hi".into()),
        ..stt_request()
    };

    let transcript = provider(&server).transcribe(request).await.unwrap();

    assert_eq!(
        server.last_request().unwrap().fields(),
        pairs(&[
            ("model", "nova-3"),
            ("smart_format", "true"),
            ("language", "hi")
        ])
    );
    assert_eq!(transcript.language.as_deref(), Some("hi"));
}

#[tokio::test]
async fn an_empty_language_asks_for_detection() {
    let request = SttRequest {
        language: Some(" ".into()),
        ..stt_request()
    };

    let fields = sent(request, &listened()).await;

    assert!(fields.contains(&("detect_language".into(), "true".into())));
    assert!(!fields.iter().any(|(name, _)| name == "language"));
}

#[tokio::test]
async fn the_detected_language_is_returned() {
    let server = replay(&json_answer(
        200,
        &with_channel("detected_language", json!("hi")),
    ))
    .await;

    let transcript = provider(&server).transcribe(stt_request()).await.unwrap();

    assert_eq!(transcript.language.as_deref(), Some("hi"));
}

#[tokio::test]
async fn a_prompt_of_three_terms_gives_three_keyterm_pairs() {
    let request = SttRequest {
        prompt: Some("Priya Deshmukh, Ahmedabad\nSurat".into()),
        language: Some("en".into()),
        ..stt_request()
    };

    let fields = sent(request, &listened()).await;

    assert_eq!(
        fields,
        pairs(&[
            ("model", "nova-3"),
            ("smart_format", "true"),
            ("language", "en"),
            ("keyterm", "Priya Deshmukh"),
            ("keyterm", "Ahmedabad"),
            ("keyterm", "Surat"),
        ])
    );
}

#[tokio::test]
async fn a_prompt_without_terms_sends_no_keyterm() {
    let request = SttRequest {
        prompt: Some(" , \n".into()),
        ..stt_request()
    };

    let fields = sent(request, &listened()).await;

    assert!(!fields.iter().any(|(name, _)| name == "keyterm"));
}

#[tokio::test]
async fn segments_ask_for_utterances_and_read_them() {
    let server = replay(&json_answer(200, &listened())).await;
    let request = SttRequest {
        detail: SttDetail::Segments,
        ..stt_request()
    };

    let transcript = provider(&server).transcribe(request).await.unwrap();

    let fields = server.last_request().unwrap().fields();
    assert_eq!(fields.last(), Some(&("utterances".into(), "true".into())));
    assert_eq!(
        transcript.segments,
        [Segment {
            start: 0.1,
            end: 0.9,
            text: "Hello there.".into(),
            ..Segment::default()
        }]
    );
    assert!(transcript.words.is_empty());
}

#[tokio::test]
async fn words_ask_for_utterances_and_read_the_punctuated_words() {
    let server = replay(&json_answer(200, &listened())).await;
    let request = SttRequest {
        detail: SttDetail::Words,
        ..stt_request()
    };

    let transcript = provider(&server).transcribe(request).await.unwrap();

    let fields = server.last_request().unwrap().fields();
    assert_eq!(fields.last(), Some(&("utterances".into(), "true".into())));
    assert_eq!(transcript.segments.len(), 1);
    assert_eq!(
        transcript.words,
        [
            Word {
                start: 0.1,
                end: 0.5,
                word: "Hello".into()
            },
            Word {
                start: 0.5,
                end: 0.9,
                word: "there".into()
            },
        ]
    );
}

#[tokio::test]
async fn a_clip_of_raw_pcm_is_refused_and_nothing_is_sent() {
    let server = silent().await;
    let request = SttRequest {
        audio: AudioInput {
            bytes: Bytes::from_static(&[0, 0, 0, 0]),
            format: AudioFormat::Pcm16 {
                sample_rate: 16_000,
            },
        },
        ..stt_request()
    };

    let error = provider(&server).transcribe(request).await.unwrap_err();

    assert_eq!(error.kind(), ErrorKind::UnsupportedFormat);
    assert!(error.refusal().is_some());
    assert!(server.last_request().is_none());
}

/// A key check against a fake Deepgram that answers the list of projects
/// with `status`.
async fn key_check(
    status: u16,
) -> Result<speakmux_core::speech::KeyCheck, speakmux_core::speech::ProviderError> {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/projects"))
        .and(header("authorization", "Token key-abc.123_XYZ"))
        .respond_with(ResponseTemplate::new(status).set_body_json(json!({ "projects": [] })))
        .expect(1)
        .mount(&server)
        .await;
    let context = ProviderContext::new(
        http_client().unwrap(),
        Credential::new("key-abc.123_XYZ".to_owned()),
    );
    let base_url = Url::parse(&format!("{}/v1/", server.uri())).unwrap();
    provider_at(base_url, context).check_key().await
}

#[tokio::test]
async fn the_key_check_reads_the_list_of_projects_with_the_key() {
    let checked = key_check(200).await.unwrap();
    assert_eq!(checked.models, Some(Vec::new()));
}

/// A fake Deepgram with two projects whose models it lists; the models of
/// the second answer with `second`.
async fn two_projects(second: u16) -> speakmux_core::speech::KeyCheck {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/projects"))
        .and(header("authorization", "Token key-abc.123_XYZ"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "projects": [
                { "project_id": "p-1", "name": "First" },
                { "project_id": "p 2", "name": "Second" }
            ]
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/projects/p-1/models"))
        .and(header("authorization", "Token key-abc.123_XYZ"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "stt": [
                { "name": "general", "canonical_name": "nova-3-general", "architecture": "nova-3",
                  "languages": ["en"], "version": "1", "uuid": "a", "batch": true,
                  "streaming": true, "formatted_output": true }
            ],
            "tts": [
                { "name": "thalia", "canonical_name": "aura-2-thalia-en", "architecture": "aura-2",
                  "languages": ["en"], "version": "1", "uuid": "b", "metadata": {} }
            ]
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/projects/p%202/models"))
        .respond_with(ResponseTemplate::new(second).set_body_json(json!({
            "stt": [],
            "tts": [
                { "name": "asteria", "canonical_name": "aura-2-asteria-en", "architecture": "aura-2" }
            ]
        })))
        .expect(1)
        .mount(&server)
        .await;
    let context = ProviderContext::new(
        http_client().unwrap(),
        Credential::new("key-abc.123_XYZ".to_owned()),
    );
    let base_url = Url::parse(&format!("{}/v1/", server.uri())).unwrap();
    provider_at(base_url, context).check_key().await.unwrap()
}

#[tokio::test]
async fn the_key_check_reads_the_models_of_each_project_with_voices_under_their_model() {
    use speakmux_core::config::ChainKind;
    use speakmux_core::speech::OfferedModel;
    let models = two_projects(200).await.models.unwrap();
    let mut aura = OfferedModel::on("aura-2", ChainKind::Tts);
    aura.voices = vec!["aura-2-asteria-en".into(), "aura-2-thalia-en".into()];
    assert_eq!(
        models,
        [
            aura,
            OfferedModel::on("nova-3", ChainKind::Stt),
            OfferedModel::on("nova-3-general", ChainKind::Stt),
        ]
    );
}

#[tokio::test]
async fn a_list_of_models_that_fails_leaves_the_key_working_without_a_list() {
    assert_eq!(two_projects(403).await.models, None);
}

#[tokio::test]
async fn a_rejected_key_fails_the_check_as_a_key_error() {
    let error = key_check(401).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Auth);
}

/// A key that may not list projects gets 403, which says nothing against
/// its speech requests: the check fails, but not as a rejected key.
#[tokio::test]
async fn a_key_that_may_not_list_projects_is_not_called_rejected() {
    let error = key_check(403).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidRequest);
}

/// The key of the fakes of the billed cost.
const BILLING_KEY: &str = "key-abc.123_XYZ";

/// A fake Deepgram whose key has the projects `p-1` and `p-2`, which answer
/// a read of the request `r-1` with `first` and `second`.
async fn billed(first: ResponseTemplate, second: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/projects"))
        .and(header("authorization", "Token key-abc.123_XYZ"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "projects": [{ "project_id": "p-1" }, { "project_id": "p-2" }]
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/projects/p-1/requests/r-1"))
        .and(header("authorization", "Token key-abc.123_XYZ"))
        .respond_with(first)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/projects/p-2/requests/r-1"))
        .and(header("authorization", "Token key-abc.123_XYZ"))
        .respond_with(second)
        .mount(&server)
        .await;
    server
}

/// What the adapter reads of the request `r-1` from `server`.
async fn billed_cost(
    server: &MockServer,
) -> Result<speakmux_core::speech::BilledCost, speakmux_core::speech::ProviderError> {
    let context = ProviderContext::new(
        http_client().unwrap(),
        Credential::new(BILLING_KEY.to_owned()),
    );
    let base_url = Url::parse(&format!("{}/v1/", server.uri())).unwrap();
    provider_at(base_url, context).billed_cost("r-1").await
}

/// A request as Deepgram's request log gives it, with `details`.
fn logged(details: serde_json::Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "request": {
            "request_id": "r-1",
            "created": "2026-12-21T10:00:00Z",
            "path": "/v1/listen",
            "api_key_id": "k-1",
            "response": { "details": details, "code": 200, "completed": "2026-12-21T10:00:01Z" }
        }
    }))
}

#[tokio::test]
async fn the_billed_cost_is_read_from_the_project_that_knows_the_request() {
    use speakmux_core::speech::BilledCost;
    let server = billed(
        ResponseTemplate::new(404),
        logged(json!({ "usd": 0.0102, "duration": 9.5 })),
    )
    .await;

    assert_eq!(billed_cost(&server).await.unwrap(), BilledCost::Usd(0.0102));
}

#[tokio::test]
async fn an_older_answer_with_the_request_at_its_top_is_read_too() {
    use speakmux_core::speech::BilledCost;
    let top = ResponseTemplate::new(200).set_body_json(json!({
        "request_id": "r-1", "response": { "details": { "usd": 0.5 } }
    }));
    let server = billed(top, ResponseTemplate::new(404)).await;

    assert_eq!(billed_cost(&server).await.unwrap(), BilledCost::Usd(0.5));
}

#[tokio::test]
async fn a_request_without_its_cost_yet_is_pending() {
    use speakmux_core::speech::BilledCost;
    let pending = ResponseTemplate::new(200).set_body_json(json!({
        "request": { "request_id": "r-1", "response": null }
    }));
    let server = billed(pending, ResponseTemplate::new(404)).await;

    assert_eq!(billed_cost(&server).await.unwrap(), BilledCost::Pending);
}

#[tokio::test]
async fn a_request_no_project_knows_is_not_found() {
    use speakmux_core::speech::BilledCost;
    let server = billed(ResponseTemplate::new(404), ResponseTemplate::new(404)).await;

    assert_eq!(billed_cost(&server).await.unwrap(), BilledCost::NotFound);
}

#[tokio::test]
async fn a_key_that_may_not_read_requests_fails_as_a_key_error() {
    let refused = ResponseTemplate::new(403).set_body_json(json!({
        "err_code": "FORBIDDEN", "err_msg": "Insufficient permissions."
    }));
    let server = billed(refused, ResponseTemplate::new(404)).await;

    let error = billed_cost(&server).await.unwrap_err();

    assert_eq!(error.kind(), ErrorKind::Auth);
    assert!(error.message().contains("usage:read"), "{error}");
    assert!(!error.to_string().contains(BILLING_KEY));
}

#[tokio::test]
async fn a_transcription_keeps_the_id_deepgram_gave_it() {
    let server = replay(&json_answer(200, &listened())).await;

    let transcript = provider(&server).transcribe(stt_request()).await.unwrap();

    assert_eq!(
        transcript.provider_requests,
        ["6f2b8d0e-0000-4000-8000-000000000001"]
    );
}
