//! Unit tests of the OpenAI provider against hand-written answers served by
//! the conformance kit's replay server, written from the shapes of OpenAI's
//! API reference, the conformance tests of what it refuses, and the cases
//! the live tests share.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod session;
mod streamed;

use std::fs;
use std::path::{Path, PathBuf};

use bytes::Bytes;
use serde_json::{Value, json};
use speakmux_core::speech::{AudioFormat, AudioInput, ErrorKind, SttProvider, SttRequest};
use speakmux_core::testkit::{Recording, ReplayServer, SttCase, replay};
use url::Url;

use crate::pass_through_check::passes_through;

use super::{BASE_URL, NATIVE, provider_at};
use crate::openai_compatible::OpenAiCompatible;

/// The one model, the one the live tests call.
pub(super) const MODEL: &str = "gpt-transcribe";

/// The model of live transcription.
pub(super) const LIVE_MODEL: &str = "gpt-live-transcribe";

/// The form field that carries the language: a list of one.
const LANGUAGE_FIELD: &str = "languages[]";

/// The words a prompt should help the model spell, spoken in `en-names.wav`.
const NAMES_PROMPT: &str = "Priya Deshmukh, Ahmedabad.";

/// The note of the recording [`documented_quota`] builds.
const QUOTA_NOTE: &str = "Not captured: built from the error shape of OpenAI's API reference, \
                          because the live tests do not provoke a rate limit. The message is \
                          written for this recording, not quoted from OpenAI.";

/// The folder of OpenAI's recordings.
pub(super) fn recordings() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/openai/recordings")
}

/// The folder of the recordings made with the Hindi clip.
pub(super) fn hindi_recordings() -> PathBuf {
    recordings().join("hi")
}

/// A clip from `testdata/audio/` at the repository root.
fn clip(name: &str) -> AudioInput {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../testdata/audio")
        .join(name);
    let bytes = fs::read(&path).unwrap_or_else(|error| panic!("cannot read {name}: {error}"));
    AudioInput {
        bytes: Bytes::from(bytes),
        format: AudioFormat::Wav,
    }
}

/// A case whose language goes in `languages[]`.
fn case(name: &str, language: &str) -> SttCase {
    SttCase {
        language_field: Some(LANGUAGE_FIELD.to_owned()),
        ..SttCase::new(MODEL, clip(name), language)
    }
}

/// A short English question, for a plain transcription and an English hint.
pub(super) fn short_case() -> SttCase {
    case("en-weather.wav", "en")
}

/// The short English question, for a live session.
pub(super) fn spoken_case() -> SttCase {
    SttCase {
        model: LIVE_MODEL.to_owned(),
        ..short_case()
    }
}

/// The same question in Hindi, for a live session.
pub(super) fn spoken_hindi_case() -> SttCase {
    SttCase {
        model: LIVE_MODEL.to_owned(),
        ..hindi_case()
    }
}

/// The same question in Hindi, for a hint that is not English and for the
/// language found.
pub(super) fn hindi_case() -> SttCase {
    case("hi-weather.wav", "hi")
}

/// A sentence with a personal name and a place, and a prompt that spells
/// them.
pub(super) fn names_case() -> SttCase {
    SttCase {
        prompt: NAMES_PROMPT.to_owned(),
        ..case("en-names.wav", "en")
    }
}

/// The answer OpenAI's reference gives for a rate limit, as the recording
/// `error_quota`, which no live call produces.
pub(super) fn documented_quota() -> Recording {
    let body = r#"{"error":{"message":"Rate limit reached for requests.","type":"requests","param":null,"code":"rate_limit_exceeded"}}"#;
    Recording {
        name: "error_quota".to_owned(),
        status: 429,
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: Bytes::from_static(body.as_bytes()),
        note: Some(QUOTA_NOTE.to_owned()),
    }
}

/// A hand-written JSON answer.
fn json_answer(status: u16, body: &Value) -> Recording {
    Recording {
        name: "handwritten".into(),
        status,
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: Bytes::from(body.to_string()),
        note: None,
    }
}

/// The provider, pointed at `server`.
fn provider(server: &ReplayServer) -> OpenAiCompatible {
    server.provider(provider_at)
}

/// A plain request of the short case.
fn plain() -> SttRequest {
    short_case().request()
}

/// The capabilities checked with the short English clip against the answers
/// the live tests saved, and the error answers. `error_quota` is built from
/// OpenAI's reference, as [`documented_quota`] says.
mod short {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings(),
        stt: super::short_case(),
        cap: [
            stt.sync,
            stt.language_hint,
            common.error_mapping,
            common.quota_detection,
            common.outbound_proxy,
        ],
        unsupported: [],
    }
}

/// The language hint and the language found, with the Hindi clip.
mod hindi {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::hindi_recordings(),
        stt: super::hindi_case(),
        cap: [stt.language_hint, stt.language_detect],
        unsupported: [],
    }
}

/// The prompt, with the clip that holds a name and a place.
mod names {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings(),
        stt: super::names_case(),
        cap: [stt.prompt],
        unsupported: [],
    }
}

/// What refuses before sending: segment and word timings.
mod refused {
    speakmux_core::provider_conformance! {
        provider: super::super::provider_at,
        recordings: super::recordings(),
        stt: super::short_case(),
        cap: [],
        unsupported: [stt.verbose, stt.word_timestamps],
    }
}

#[test]
fn the_base_url_is_a_url_under_v1() {
    let url = Url::parse(BASE_URL).unwrap();

    assert_eq!(url.scheme(), "https");
    assert_eq!(url.host_str(), Some("api.openai.com"));
    assert_eq!(url.path(), "/v1");
}

#[tokio::test]
async fn a_transcription_sends_the_model_and_json_with_the_key_as_a_bearer_token() {
    let body = json!({ "text": "What is the weather like today?",
                       "languages": [{ "code": "en" }],
                       "usage": { "type": "duration", "seconds": 3 } });
    let server = replay(&json_answer(200, &body)).await;

    let transcript = provider(&server).transcribe(plain()).await.unwrap();

    let seen = server.last_request().unwrap();
    assert_eq!(seen.method, "POST");
    assert_eq!(seen.path, "/v1/audio/transcriptions");
    assert!(seen.header_names.contains(&"authorization".to_owned()));
    let mut fields = seen.fields();
    fields.sort();
    assert_eq!(
        fields,
        vec![
            ("model".to_owned(), MODEL.to_owned()),
            ("response_format".to_owned(), "json".to_owned()),
        ]
    );
    assert_eq!(transcript.text, "What is the weather like today?");
    assert_eq!(transcript.language.as_deref(), Some("en"));
    assert_eq!(transcript.duration_seconds, Some(3.0));
}

#[tokio::test]
async fn the_language_goes_as_a_list_of_one_and_never_as_language() {
    let server = replay(&json_answer(200, &json!({ "text": "hello" }))).await;
    let request = SttRequest {
        language: Some("hi".into()),
        prompt: Some(NAMES_PROMPT.into()),
        ..plain()
    };

    provider(&server).transcribe(request).await.unwrap();

    let mut fields = server.last_request().unwrap().fields();
    fields.sort();
    assert_eq!(
        fields,
        vec![
            ("languages[]".to_owned(), "hi".to_owned()),
            ("model".to_owned(), MODEL.to_owned()),
            ("prompt".to_owned(), NAMES_PROMPT.to_owned()),
            ("response_format".to_owned(), "json".to_owned()),
        ]
    );
}

#[tokio::test]
async fn no_language_found_leaves_the_language_out() {
    let body = json!({ "text": "hmm", "languages": [] });
    let server = replay(&json_answer(200, &body)).await;

    let transcript = provider(&server).transcribe(plain()).await.unwrap();

    assert_eq!(transcript.language, None);
}

#[tokio::test]
async fn openai_errors_keep_their_kinds() {
    let cases = [
        (401, "invalid_api_key", ErrorKind::Auth),
        (404, "model_not_found", ErrorKind::InvalidRequest),
        (400, "invalid_value", ErrorKind::InvalidRequest),
        (429, "insufficient_quota", ErrorKind::Quota),
        (500, "server_error", ErrorKind::Upstream),
    ];
    for (status, code, kind) in cases {
        let body = json!({ "error": { "message": "private-message", "type": "error",
                                      "param": null, "code": code } });
        let server = replay(&json_answer(status, &body)).await;

        let error = provider(&server).transcribe(plain()).await.unwrap_err();

        assert_eq!(error.kind(), kind, "{status} {code}");
        assert_eq!(error.status(), Some(status));
    }
}

#[tokio::test]
async fn a_key_test_keeps_only_the_listed_models() {
    let body = json!({ "object": "list", "data": [
        { "id": "gpt-5.5", "object": "model", "owned_by": "system" },
        { "id": "whisper-1", "object": "model", "owned_by": "openai-internal" },
        { "id": "gpt-live-transcribe", "object": "model", "owned_by": "system" },
        { "id": "gpt-transcribe", "object": "model", "owned_by": "system" },
        { "id": "tts-1", "object": "model", "owned_by": "openai-internal" },
    ] });
    let server = replay(&json_answer(200, &body)).await;

    let check = provider(&server).check_key().await.unwrap();

    let seen = server.last_request().unwrap();
    assert_eq!(seen.method, "GET");
    assert_eq!(seen.path, "/v1/models");
    let usable = crate::registry::usable_models("openai", &check.models.unwrap());
    let ids: Vec<&str> = usable.iter().map(|model| model.id.as_str()).collect();
    assert_eq!(ids, vec![MODEL, LIVE_MODEL]);
}

#[test]
fn the_registry_builds_speech_to_text_only() {
    let sides = crate::registry::sides("openai").unwrap();

    assert!(sides.stt);
    assert!(!sides.tts);
}

#[test]
fn the_documented_quota_answer_is_a_quota_error_with_no_secret() {
    let quota = documented_quota();

    assert_eq!(quota.status, 429);
    assert_eq!(super::scrub::fit_to_save(quota.clone()), Ok(quota));
}

/// Both models have a price the gateway can estimate a cost from: in US
/// dollars per audio hour, with the page it was read from.
#[test]
fn cap_common_cost_estimate() {
    use speakmux_core::config::ChainKind;
    use speakmux_core::manifest::Kind;

    let manifest = crate::registry::manifest("openai").unwrap();
    assert_eq!(manifest.models.len(), 2);
    let live = manifest.models[1].live_price.as_ref().unwrap();
    assert!(live.source.starts_with("https://"));
    let hour = crate::registry::cost(live, Kind::Stt, Some(3_600.0), None).unwrap();
    assert!((hour - 1.02).abs() < 1e-12);
    let price = crate::registry::price("openai", ChainKind::Stt, MODEL, crate::registry::PRICED_ON)
        .unwrap();
    assert!(price.source.starts_with("https://"));
    let hour = crate::registry::cost(price, Kind::Stt, Some(3_600.0), None).unwrap();
    assert!((hour - 0.27).abs() < 1e-12);
    let minute = crate::registry::cost(price, Kind::Stt, Some(60.0), None).unwrap();
    assert!((minute - 0.0045).abs() < 1e-12);
}

#[tokio::test]
async fn cap_common_passthrough() {
    passes_through(NATIVE, "authorization", "Bearer zq-provider-key").await;
}
