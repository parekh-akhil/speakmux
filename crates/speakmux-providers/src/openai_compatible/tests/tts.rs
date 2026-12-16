//! Synthesis and the voice list: the request the adapter sends and the answer
//! it reads.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;
use speakmux_core::speech::{AudioFormat, ErrorKind, TtsField, TtsProvider, TtsRequest, Voice};
use speakmux_core::testkit::{TtsCase, checks, replay, silent, test_context};

use super::super::{Capability, OpenAiCompatible, VendorOptions};
use super::{WAV, answer, json_answer, pairs, provider, provider_with, tts_request};

fn wav_answer() -> speakmux_core::testkit::Recording {
    answer(200, &[("content-type", "audio/wav")], WAV)
}

#[tokio::test]
async fn synthesize_sends_the_json_fields_without_a_speed_and_returns_the_audio() {
    let server = replay(&wav_answer()).await;

    let speech = provider(&server).synthesize(tts_request()).await.unwrap();

    let seen = server.last_request().unwrap();
    assert_eq!(seen.method, "POST");
    assert_eq!(seen.path, "/v1/audio/speech");
    assert!(seen.header_names.contains(&"authorization".to_owned()));
    assert!(seen.header_names.contains(&"content-type".to_owned()));
    let mut fields = seen.fields();
    fields.sort();
    assert_eq!(
        fields,
        pairs(&[
            ("input", "Hello there."),
            ("model", "speech-test"),
            ("response_format", "wav"),
            ("voice", "ava"),
        ])
    );
    assert_eq!(speech.audio.as_ref(), WAV);
    assert_eq!(speech.format, AudioFormat::Wav);
}

#[tokio::test]
async fn the_speed_is_sent_when_set() {
    let server = replay(&wav_answer()).await;
    let request = TtsRequest {
        speed: Some(1.25),
        ..tts_request()
    };

    provider(&server).synthesize(request).await.unwrap();

    let fields = server.last_request().unwrap().fields();
    assert!(fields.contains(&("speed".to_owned(), "1.25".to_owned())));
}

#[tokio::test]
async fn instructions_are_sent_when_set() {
    let server = replay(&wav_answer()).await;
    let request = TtsRequest {
        instructions: Some("Speak softly.".into()),
        ..tts_request()
    };

    let speech = provider(&server).synthesize(request).await.unwrap();

    let fields = server.last_request().unwrap().fields();
    assert!(
        fields.contains(&("instructions".to_owned(), "Speak softly.".to_owned())),
        "{fields:?}"
    );
    assert!(speech.ignored.is_empty());
}

#[tokio::test]
async fn instructions_a_vendor_cannot_use_are_not_sent_and_are_listed_as_ignored() {
    let server = replay(&wav_answer()).await;
    let options = VendorOptions {
        unsupported: BTreeSet::from([Capability::Instructions]),
        ..VendorOptions::default()
    };
    let provider = provider_with(&server, options);
    let request = TtsRequest {
        instructions: Some("Speak softly.".into()),
        ..tts_request()
    };

    let speech = provider.synthesize(request).await.unwrap();
    let fields = server.last_request().unwrap().fields();
    let plain = provider.synthesize(tts_request()).await.unwrap();

    assert_eq!(speech.audio.as_ref(), WAV);
    assert_eq!(speech.ignored, [TtsField::Instructions]);
    assert!(
        fields.iter().all(|(name, _)| name != "instructions"),
        "{fields:?}"
    );
    assert!(plain.ignored.is_empty());
}

/// The format has no field for the language: it is never sent, and the
/// speech says so, after the instructions when those are ignored too.
#[tokio::test]
async fn a_language_is_not_sent_and_is_listed_as_ignored() {
    let server = replay(&wav_answer()).await;
    let request = TtsRequest {
        language: Some("en".into()),
        instructions: Some("Speak softly.".into()),
        ..tts_request()
    };
    let options = VendorOptions {
        unsupported: BTreeSet::from([Capability::Instructions]),
        ..VendorOptions::default()
    };

    let speech = provider(&server).synthesize(request.clone()).await.unwrap();
    let fields = server.last_request().unwrap().fields();
    let neither = provider_with(&server, options);
    let neither = neither.synthesize(request).await.unwrap();

    assert_eq!(speech.ignored, [TtsField::Language]);
    assert_eq!(
        neither.ignored,
        [TtsField::Instructions, TtsField::Language]
    );
    assert!(
        fields.iter().all(|(name, _)| name != "language"),
        "{fields:?}"
    );
}

#[tokio::test]
async fn a_speed_of_1_is_sent_when_the_vendor_supports_a_speed() {
    let server = replay(&wav_answer()).await;
    let request = TtsRequest {
        speed: Some(1.0),
        ..tts_request()
    };

    provider(&server).synthesize(request).await.unwrap();

    let fields = server.last_request().unwrap().fields();
    assert!(
        fields.contains(&("speed".to_owned(), "1.0".to_owned())),
        "{fields:?}"
    );
}

#[tokio::test]
async fn the_response_format_is_the_name_of_the_requested_format() {
    let pcm = AudioFormat::Pcm16 {
        sample_rate: 24_000,
    };
    let formats = [
        (AudioFormat::Wav, "wav"),
        (AudioFormat::Mp3, "mp3"),
        (AudioFormat::Flac, "flac"),
        (AudioFormat::Ogg, "ogg"),
        (AudioFormat::Opus, "opus"),
        (AudioFormat::Webm, "webm"),
        (AudioFormat::M4a, "m4a"),
        (pcm, "pcm"),
    ];
    let server = replay(&answer(200, &[], b"audio-bytes")).await;
    for (format, name) in formats {
        let request = TtsRequest {
            format,
            ..tts_request()
        };

        let speech = provider(&server).synthesize(request).await.unwrap();

        let fields = server.last_request().unwrap().fields();
        let sent = ("response_format".to_owned(), name.to_owned());
        assert!(fields.contains(&sent), "{fields:?}");
        assert_eq!(speech.format, format);
        assert_eq!(speech.audio.as_ref(), b"audio-bytes");
    }
}

/// A request for 16-bit PCM at `sample_rate`.
fn pcm_request(sample_rate: u32) -> TtsRequest {
    TtsRequest {
        format: AudioFormat::Pcm16 { sample_rate },
        ..tts_request()
    }
}

#[tokio::test]
async fn pcm_at_another_rate_than_the_vendor_returns_is_refused_and_sends_nothing() {
    let server = silent().await;
    for sample_rate in [8_000, 16_000, 44_100, 48_000] {
        let error = provider(&server)
            .synthesize(pcm_request(sample_rate))
            .await
            .unwrap_err();

        assert_eq!(error.kind(), ErrorKind::UnsupportedFormat, "{sample_rate}");
        assert_eq!(error.code(), "unsupported_format");
        assert!(!error.is_retryable());
        assert_eq!(error.status(), None);
        assert!(error.to_string().contains("24000 Hz"), "{error}");
        assert!(server.last_request().is_none(), "{sample_rate}");
    }
}

#[tokio::test]
async fn a_vendor_pcm_rate_changes_what_is_accepted_and_how_the_audio_is_labelled() {
    let options = VendorOptions {
        pcm_sample_rate: 16_000,
        ..VendorOptions::default()
    };
    let quiet = silent().await;

    let error = provider_with(&quiet, options.clone())
        .synthesize(pcm_request(24_000))
        .await
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::UnsupportedFormat);
    assert!(error.to_string().contains("16000 Hz"), "{error}");
    assert!(quiet.last_request().is_none());

    let server = replay(&answer(200, &[], b"audio-bytes")).await;

    let speech = provider_with(&server, options)
        .synthesize(pcm_request(16_000))
        .await
        .unwrap();

    let fields = server.last_request().unwrap().fields();
    assert!(fields.contains(&("response_format".to_owned(), "pcm".to_owned())));
    let labelled = AudioFormat::Pcm16 {
        sample_rate: 16_000,
    };
    assert_eq!(speech.format, labelled);
}

#[tokio::test]
async fn a_vendor_with_its_own_pcm_rate_passes_the_pcm_check_with_a_case_at_that_rate() {
    let options = VendorOptions {
        pcm_sample_rate: 16_000,
        ..VendorOptions::default()
    };
    let server = replay(&answer(200, &[], b"audio-bytes")).await;
    let case = TtsCase {
        pcm_sample_rate: 16_000,
        ..TtsCase::new("speech-test", "ava", "Hello there.", AudioFormat::Wav)
    };

    checks::tts_format_pcm(&provider_with(&server, options), &case).await;

    let fields = server.last_request().unwrap().fields();
    assert!(fields.contains(&("response_format".to_owned(), "pcm".to_owned())));
}

#[tokio::test]
async fn a_json_answer_to_synthesis_is_an_invalid_response_that_hides_the_body() {
    let body = json!({ "status": "queued", "note": "private-words" });
    for content_type in ["application/json", "application/json; charset=utf-8"] {
        let recording = answer(
            200,
            &[("content-type", content_type)],
            body.to_string().as_bytes(),
        );
        let server = replay(&recording).await;

        let error = provider(&server)
            .synthesize(tts_request())
            .await
            .unwrap_err();

        assert_eq!(error.kind(), ErrorKind::InvalidResponse, "{content_type}");
        assert_eq!(error.status(), Some(200));
        assert!(!error.to_string().contains("private-words"), "{error}");
    }
}

#[tokio::test]
async fn an_empty_answer_to_synthesis_is_an_invalid_response() {
    let server = replay(&answer(200, &[("content-type", "audio/wav")], b"")).await;

    let error = provider(&server)
        .synthesize(tts_request())
        .await
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::InvalidResponse);
}

#[tokio::test]
async fn a_rejected_synthesis_is_mapped_like_any_other_error() {
    let body = json!({ "error": { "message": "no such voice" } });
    let server = replay(&json_answer(400, &body)).await;

    let error = provider(&server)
        .synthesize(tts_request())
        .await
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::InvalidRequest);
    assert_eq!(error.to_string(), "no such voice");
}

#[tokio::test]
async fn the_speech_url_is_the_same_with_or_without_a_final_slash() {
    for base in ["v1", "v1/"] {
        let server = replay(&wav_answer()).await;
        let base_url = server.url().join(&format!("/{base}")).unwrap();
        let provider = OpenAiCompatible::new(base_url, test_context(), VendorOptions::default());

        provider.synthesize(tts_request()).await.unwrap();

        let seen = server.last_request().unwrap();
        assert_eq!(seen.path, "/v1/audio/speech", "{base}");
    }
}

fn voice(id: &str, name: &str, languages: &[&str]) -> Voice {
    Voice {
        id: id.into(),
        name: name.into(),
        languages: languages.iter().map(|code| (*code).to_owned()).collect(),
    }
}

/// Options with two models, each with voices of its own.
fn two_models() -> VendorOptions {
    VendorOptions {
        voices: BTreeMap::from([
            (
                "speech-test".to_owned(),
                vec![voice("ava", "Ava", &["en"]), voice("ben", "Ben", &[])],
            ),
            ("speech-other".to_owned(), vec![voice("cy", "Cy", &["cy"])]),
        ]),
        ..VendorOptions::default()
    }
}

#[tokio::test]
async fn voices_returns_the_list_of_the_model_asked_about_without_a_request() {
    let server = silent().await;
    let provider = provider_with(&server, two_models());

    let first = provider.voices("speech-test").await.unwrap();
    let second = provider.voices("speech-other").await.unwrap();

    assert_eq!(
        first,
        [voice("ava", "Ava", &["en"]), voice("ben", "Ben", &[])]
    );
    assert_eq!(second, [voice("cy", "Cy", &["cy"])]);
    assert!(server.last_request().is_none());
}

#[tokio::test]
async fn a_model_without_a_voice_list_has_an_empty_one() {
    let server = silent().await;
    let provider = provider_with(&server, two_models());

    for unknown in ["speech-third", "", "Speech-Test", "speech-test "] {
        let listed = provider.voices(unknown).await.unwrap();

        assert!(listed.is_empty(), "`{unknown}`: {listed:?}");
    }
    assert!(server.last_request().is_none());
}

#[tokio::test]
async fn the_default_options_have_no_voices_and_refuse_nothing() {
    let options = VendorOptions::default();
    assert!(options.voices.is_empty());
    assert!(options.unsupported.is_empty());
    assert_eq!(options.pcm_sample_rate, 24_000);

    let server = silent().await;
    let listed = provider(&server).voices("speech-test").await.unwrap();
    assert!(listed.is_empty());
}
