//! A capability the vendor options list as unsupported is refused before any
//! request is sent.

use std::collections::BTreeSet;

use bytes::Bytes;
use serde_json::json;
use speakmux_core::speech::{
    AudioFormat, AudioInput, ErrorKind, ProviderError, SttDetail, SttProvider, SttRequest,
    TtsProvider, TtsRequest,
};
use speakmux_core::testkit::{ReplayServer, SttCase, TtsCase, replay, silent, unsupported};

use super::super::{Capability, OpenAiCompatible, VendorOptions};
use super::{WAV, answer, json_answer, pairs, provider_with, stt_request, tts_request};

/// The adapter refusing exactly `refused`, pointed at `server`.
fn refusing(server: &ReplayServer, refused: &[Capability]) -> OpenAiCompatible {
    let options = VendorOptions {
        unsupported: refused.iter().copied().collect(),
        ..VendorOptions::default()
    };
    provider_with(server, options)
}

fn stt_case() -> SttCase {
    let audio = AudioInput {
        bytes: Bytes::from_static(WAV),
        format: AudioFormat::Wav,
    };
    SttCase::new("whisper-test", audio, "en")
}

fn tts_case() -> TtsCase {
    TtsCase::new("speech-test", "ava", "Hello there.", AudioFormat::Flac)
}

fn assert_refused<T>(result: Result<T, ProviderError>, server: &ReplayServer, what: &str) {
    let Err(error) = result else {
        panic!("{what}: the call succeeded");
    };
    assert_eq!(error.kind(), ErrorKind::UnsupportedCapability, "{what}");
    assert!(!error.is_retryable(), "{what}");
    let refusal = error.refusal().expect("a refusal of the gateway's own");
    assert_eq!(refusal.reason(), error.message(), "{what}");
    assert!(
        server.last_request().is_none(),
        "{what}: a request was sent"
    );
}

#[tokio::test]
async fn a_refused_language_hint_sends_nothing() {
    let server = silent().await;
    let provider = refusing(&server, &[Capability::LanguageHint]);
    unsupported::stt_language_hint(&provider, &stt_case(), &server).await;
}

#[tokio::test]
async fn a_refused_prompt_sends_nothing() {
    let server = silent().await;
    let provider = refusing(&server, &[Capability::Prompt]);
    unsupported::stt_prompt(&provider, &stt_case(), &server).await;
}

#[tokio::test]
async fn refused_segments_send_nothing() {
    let server = silent().await;
    let provider = refusing(&server, &[Capability::Segments]);
    unsupported::stt_verbose(&provider, &stt_case(), &server).await;
}

#[tokio::test]
async fn refused_word_timestamps_send_nothing() {
    let server = silent().await;
    let provider = refusing(&server, &[Capability::WordTimestamps]);
    unsupported::stt_word_timestamps(&provider, &stt_case(), &server).await;
}

#[tokio::test]
async fn refused_segments_also_refuse_word_timestamps() {
    let server = silent().await;
    let provider = refusing(&server, &[Capability::Segments]);
    unsupported::stt_word_timestamps(&provider, &stt_case(), &server).await;
}

#[tokio::test]
async fn refused_word_timestamps_still_allow_segments() {
    let body =
        json!({ "text": "hello", "segments": [{ "start": 0.0, "end": 1.0, "text": "hello" }] });
    let server = replay(&json_answer(200, &body)).await;
    let provider = refusing(&server, &[Capability::WordTimestamps]);
    let request = SttRequest {
        detail: SttDetail::Segments,
        ..stt_request()
    };

    let transcript = provider.transcribe(request).await.unwrap();

    assert_eq!(transcript.segments.len(), 1);
}

#[tokio::test]
async fn a_refused_speed_sends_nothing() {
    let server = silent().await;
    let provider = refusing(&server, &[Capability::Speed]);
    unsupported::tts_speed(&provider, &tts_case(), &server).await;
}

#[tokio::test]
async fn a_refused_speed_of_1_25_sends_nothing() {
    let server = silent().await;
    let provider = refusing(&server, &[Capability::Speed]);
    let request = TtsRequest {
        speed: Some(1.25),
        ..tts_request()
    };

    let result = provider.synthesize(request).await;

    assert_refused(result, &server, "a speed of 1.25");
}

#[tokio::test]
async fn every_speed_but_exactly_1_is_refused_when_speed_is_unsupported() {
    let server = silent().await;
    let provider = refusing(&server, &[Capability::Speed]);
    for speed in [0.5, 0.999, 1.001, 2.0, 0.0, -1.0, f32::NAN, f32::INFINITY] {
        let request = TtsRequest {
            speed: Some(speed),
            ..tts_request()
        };

        let result = provider.synthesize(request).await;

        assert_refused(result, &server, &format!("a speed of {speed}"));
    }
}

#[tokio::test]
async fn a_speed_of_1_is_not_refused_and_is_sent_without_a_speed_field() {
    let server = replay(&answer(200, &[("content-type", "audio/wav")], WAV)).await;
    let provider = refusing(&server, &[Capability::Speed]);
    let request = TtsRequest {
        speed: Some(1.0),
        ..tts_request()
    };

    let speech = provider.synthesize(request).await.unwrap();

    assert_eq!(speech.audio.as_ref(), WAV);
    let mut fields = server.last_request().unwrap().fields();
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
}

#[tokio::test]
async fn a_refused_voice_list_sends_nothing() {
    let server = silent().await;
    let provider = refusing(&server, &[Capability::Voices]);
    unsupported::tts_voices(&provider, &tts_case(), &server).await;
}

#[tokio::test]
async fn the_four_tracked_output_formats_can_be_refused() {
    let server = silent().await;
    let case = tts_case();

    let provider = refusing(&server, &[Capability::FormatWav]);
    unsupported::tts_format_wav(&provider, &case, &server).await;
    let provider = refusing(&server, &[Capability::FormatMp3]);
    unsupported::tts_format_mp3(&provider, &case, &server).await;
    let provider = refusing(&server, &[Capability::FormatOpus]);
    unsupported::tts_format_opus(&provider, &case, &server).await;
    let provider = refusing(&server, &[Capability::FormatPcm]);
    unsupported::tts_format_pcm(&provider, &case, &server).await;
}

#[tokio::test]
async fn every_output_format_can_be_refused_whatever_the_sample_rate() {
    let formats = [
        (AudioFormat::Wav, Capability::FormatWav),
        (AudioFormat::Mp3, Capability::FormatMp3),
        (AudioFormat::Flac, Capability::FormatFlac),
        (AudioFormat::Ogg, Capability::FormatOgg),
        (AudioFormat::Opus, Capability::FormatOpus),
        (AudioFormat::Webm, Capability::FormatWebm),
        (AudioFormat::M4a, Capability::FormatM4a),
        (
            AudioFormat::Pcm16 { sample_rate: 8_000 },
            Capability::FormatPcm,
        ),
        (
            AudioFormat::Pcm16 {
                sample_rate: 48_000,
            },
            Capability::FormatPcm,
        ),
    ];
    let server = silent().await;
    for (format, capability) in formats {
        let provider = refusing(&server, &[capability]);
        let request = TtsRequest {
            format,
            ..tts_request()
        };
        let result = provider.synthesize(request).await;
        assert_refused(result, &server, &format!("{capability:?}"));
    }
}

#[tokio::test]
async fn a_refusal_names_what_is_not_supported() {
    let server = silent().await;
    let provider = refusing(&server, &[Capability::Speed]);
    let request = TtsRequest {
        speed: Some(1.5),
        ..tts_request()
    };

    let error = provider.synthesize(request).await.unwrap_err();

    assert_eq!(error.kind(), ErrorKind::UnsupportedCapability);
    assert_eq!(error.code(), "unsupported_capability");
    assert_eq!(
        error.to_string(),
        "this provider does not support a speaking speed other than 1.0"
    );
}

#[tokio::test]
async fn a_request_that_needs_nothing_refused_is_still_sent() {
    let every: BTreeSet<Capability> = [
        Capability::LanguageHint,
        Capability::Prompt,
        Capability::Segments,
        Capability::WordTimestamps,
        Capability::Speed,
        Capability::Voices,
        Capability::FormatMp3,
        Capability::FormatFlac,
        Capability::FormatOgg,
        Capability::FormatOpus,
        Capability::FormatWebm,
        Capability::FormatM4a,
        Capability::FormatPcm,
    ]
    .into();
    let options = VendorOptions {
        unsupported: every,
        ..VendorOptions::default()
    };

    let heard = replay(&json_answer(200, &json!({ "text": "hello" }))).await;
    let transcript = provider_with(&heard, options.clone())
        .transcribe(stt_request())
        .await
        .unwrap();
    assert_eq!(transcript.text, "hello");

    let spoken = replay(&answer(200, &[("content-type", "audio/wav")], WAV)).await;
    let speech = provider_with(&spoken, options)
        .synthesize(tts_request())
        .await
        .unwrap();
    assert_eq!(speech.audio.as_ref(), WAV);
}

/// The servers this adapter is for have no live sessions in common.
#[tokio::test]
async fn unsupported_stt_live() {
    let server = silent().await;
    unsupported::stt_live(&refusing(&server, &[]), &stt_case(), &server).await;
}

#[tokio::test]
async fn unsupported_stt_live_partials() {
    let server = silent().await;
    unsupported::stt_live_partials(&refusing(&server, &[]), &stt_case(), &server).await;
}
