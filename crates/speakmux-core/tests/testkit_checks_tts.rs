//! The conformance kit: the text-to-speech, error and unsupported checks pass
//! on a good answer and panic on one that breaks the capability's contract.
#![cfg(feature = "testkit")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Mutex;

use async_trait::async_trait;
use bytes::Bytes;
use speakmux_core::speech::{
    AudioFormat, ErrorKind, ProviderError, Speech, TtsProvider, TtsRequest, Voice,
};
use speakmux_core::testkit::{
    Beat, DEFAULT_PCM_SAMPLE_RATE, DEFAULT_SPEED, ScriptedSpeech, TtsCase, checks, run, silent,
    unsupported,
};

const WAV: &[u8] = b"RIFF\x24\x00\x00\x00WAVEfmt ";
const PCM: AudioFormat = AudioFormat::Pcm16 { sample_rate: 24000 };

/// A provider that sends nothing and always gives the same answers.
struct Fixed {
    speech: Result<Speech, ProviderError>,
    voices: Vec<Voice>,
    asked: Mutex<Option<TtsRequest>>,
}

impl Fixed {
    fn speaking(audio: &'static [u8], format: AudioFormat) -> Self {
        Self {
            speech: Ok(Speech {
                provider_requests: Vec::new(),
                audio: Bytes::from_static(audio),
                format,
                ignored: Vec::new(),
                tokens: None,
            }),
            voices: Vec::new(),
            asked: Mutex::new(None),
        }
    }

    fn listing(ids: &[&str]) -> Self {
        let voices = ids.iter().map(|id| voice(id)).collect();
        Self {
            voices,
            ..Self::speaking(WAV, AudioFormat::Wav)
        }
    }

    fn asked(&self) -> TtsRequest {
        self.asked.lock().unwrap().clone().unwrap()
    }
}

#[async_trait]
impl TtsProvider for Fixed {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        *self.asked.lock().unwrap() = Some(request);
        self.speech.clone()
    }

    async fn voices(&self, _model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(self.voices.clone())
    }
}

fn voice(id: &str) -> Voice {
    Voice {
        id: id.into(),
        name: id.to_uppercase(),
        languages: Vec::new(),
    }
}

fn case() -> TtsCase {
    TtsCase::new("model-a", "ava", "Hello there.", AudioFormat::Flac)
}

fn failure(kind: ErrorKind) -> Result<Speech, ProviderError> {
    Err(ProviderError::new(kind, "upstream said no"))
}

#[test]
fn a_case_builds_the_plain_request() {
    let case = case();
    assert_eq!(case.speed, DEFAULT_SPEED);
    assert_eq!(case.pcm_sample_rate, DEFAULT_PCM_SAMPLE_RATE);
    assert_eq!(DEFAULT_PCM_SAMPLE_RATE, 24_000);
    assert_eq!(case.speed_field.as_deref(), Some("speed"));
    assert_eq!(
        case.request(),
        TtsRequest {
            model: "model-a".into(),
            input: "Hello there.".into(),
            voice: "ava".into(),
            language: None,
            format: AudioFormat::Flac,
            speed: None,
            instructions: None,
        }
    );
}

#[test]
fn synthesis_passes_on_audio_and_sends_the_plain_request() {
    let provider = Fixed::speaking(b"fLaC", AudioFormat::Flac);
    run(checks::tts_synthesis(&provider, &case()));
    assert_eq!(provider.asked(), case().request());
}

#[test]
#[should_panic(expected = "tts.synthesis: the audio is empty")]
fn synthesis_panics_on_empty_audio() {
    let provider = Fixed::speaking(b"", AudioFormat::Flac);
    run(checks::tts_synthesis(&provider, &case()));
}

#[test]
#[should_panic(expected = "tts.synthesis: the call failed with a Timeout error: upstream said no")]
fn synthesis_panics_when_the_call_fails() {
    let provider = Fixed {
        speech: failure(ErrorKind::Timeout),
        ..Fixed::listing(&[])
    };
    run(checks::tts_synthesis(&provider, &case()));
}

#[test]
fn format_wav_passes_on_a_riff_wave_header_and_asks_for_wav() {
    let provider = Fixed::speaking(WAV, AudioFormat::Wav);
    run(checks::tts_format_wav(&provider, &case()));
    assert_eq!(provider.asked().format, AudioFormat::Wav);
}

#[test]
#[should_panic(expected = "tts.format_wav: the audio is not a RIFF WAVE file")]
fn format_wav_panics_on_another_container() {
    let provider = Fixed::speaking(b"RIFF\x24\x00\x00\x00AVI LIST", AudioFormat::Wav);
    run(checks::tts_format_wav(&provider, &case()));
}

#[test]
#[should_panic(expected = "tts.format_wav: the audio is not a RIFF WAVE file")]
fn format_wav_panics_on_audio_shorter_than_the_header() {
    let provider = Fixed::speaking(b"RIFF", AudioFormat::Wav);
    run(checks::tts_format_wav(&provider, &case()));
}

#[test]
fn the_other_format_checks_pass_when_the_format_comes_back() {
    let mp3 = Fixed::speaking(b"ID3", AudioFormat::Mp3);
    run(checks::tts_format_mp3(&mp3, &case()));
    assert_eq!(mp3.asked().format, AudioFormat::Mp3);

    let opus = Fixed::speaking(b"OggS", AudioFormat::Opus);
    run(checks::tts_format_opus(&opus, &case()));
    assert_eq!(opus.asked().format, AudioFormat::Opus);

    let pcm = Fixed::speaking(b"\x00\x01", PCM);
    run(checks::tts_format_pcm(&pcm, &case()));
    assert_eq!(pcm.asked().format, PCM);
}

#[test]
#[should_panic(expected = "tts.format_mp3: the returned format is Wav, not Mp3")]
fn format_mp3_panics_on_another_format() {
    let provider = Fixed::speaking(WAV, AudioFormat::Wav);
    run(checks::tts_format_mp3(&provider, &case()));
}

#[test]
#[should_panic(expected = "tts.format_opus: the returned format is Ogg, not Opus")]
fn format_opus_panics_on_another_format() {
    let provider = Fixed::speaking(b"OggS", AudioFormat::Ogg);
    run(checks::tts_format_opus(&provider, &case()));
}

/// 16-bit PCM at 16000 Hz, the rate of a vendor that differs from the default.
const PCM_16K: AudioFormat = AudioFormat::Pcm16 {
    sample_rate: 16_000,
};

fn case_at_16k() -> TtsCase {
    TtsCase {
        pcm_sample_rate: 16_000,
        ..case()
    }
}

#[test]
fn format_pcm_asks_for_the_sample_rate_of_the_case() {
    let provider = Fixed::speaking(b"\x00\x01", PCM_16K);
    run(checks::tts_format_pcm(&provider, &case_at_16k()));
    assert_eq!(provider.asked().format, PCM_16K);
}

#[test]
#[should_panic(
    expected = "tts.format_pcm: the returned format is Pcm16 { sample_rate: 24000 }, not Pcm16 { sample_rate: 16000 }"
)]
fn format_pcm_panics_on_another_sample_rate_than_the_case_names() {
    let provider = Fixed::speaking(b"\x00\x01", PCM);
    run(checks::tts_format_pcm(&provider, &case_at_16k()));
}

#[test]
fn a_refused_format_pcm_is_asked_for_at_the_sample_rate_of_the_case() {
    run(async {
        let server = silent().await;
        let provider = Fixed {
            speech: failure(ErrorKind::UnsupportedCapability),
            ..Fixed::listing(&[])
        };
        unsupported::tts_format_pcm(&provider, &case_at_16k(), &server).await;
        assert_eq!(provider.asked().format, PCM_16K);
    });
}

#[test]
#[should_panic(expected = "tts.format_pcm: the audio is empty")]
fn format_pcm_panics_on_empty_audio() {
    let provider = Fixed::speaking(b"", PCM);
    run(checks::tts_format_pcm(&provider, &case()));
}

#[test]
fn voices_passes_on_unique_ids() {
    run(checks::tts_voices(
        &Fixed::listing(&["ava", "ben"]),
        &case(),
    ));
}

#[test]
#[should_panic(expected = "tts.voices: the voice list is empty")]
fn voices_panics_on_an_empty_list() {
    run(checks::tts_voices(&Fixed::listing(&[]), &case()));
}

#[test]
#[should_panic(expected = "tts.voices: the voice id `ava` appears more than once")]
fn voices_panics_on_a_repeated_id() {
    run(checks::tts_voices(
        &Fixed::listing(&["ava", "ben", "ava"]),
        &case(),
    ));
}

#[test]
fn speed_passes_live_and_sends_the_speed() {
    let provider = Fixed::speaking(WAV, AudioFormat::Flac);
    run(checks::tts_speed(&provider, &case(), None));
    assert_eq!(provider.asked().speed, Some(DEFAULT_SPEED));
}

#[test]
#[should_panic(expected = "tts.speed: the request did not carry the speed 1.25")]
fn speed_panics_when_the_request_lacks_the_speed() {
    run(async {
        let server = silent().await;
        let provider = Fixed::speaking(WAV, AudioFormat::Flac);
        checks::tts_speed(&provider, &case(), Some(&server)).await;
    });
}

#[test]
fn error_mapping_passes_on_auth_and_invalid_request() {
    checks::common_error_mapping(
        &failure(ErrorKind::Auth),
        &failure(ErrorKind::InvalidRequest),
    );
}

#[test]
#[should_panic(
    expected = "common.error_mapping: `error_auth` gave an Upstream error: upstream said no, not an Auth error"
)]
fn error_mapping_panics_when_the_rejected_key_is_not_auth() {
    checks::common_error_mapping(
        &failure(ErrorKind::Upstream),
        &failure(ErrorKind::InvalidRequest),
    );
}

#[test]
#[should_panic(
    expected = "common.error_mapping: `error_bad_request` gave an Auth error: upstream said no, not an InvalidRequest error"
)]
fn error_mapping_panics_when_the_bad_request_is_not_invalid_request() {
    checks::common_error_mapping(&failure(ErrorKind::Auth), &failure(ErrorKind::Auth));
}

#[test]
#[should_panic(expected = "common.error_mapping: `error_auth` gave a success, not an Auth error")]
fn error_mapping_panics_when_an_error_response_is_read_as_success() {
    checks::common_error_mapping(&Ok(()), &failure(ErrorKind::InvalidRequest));
}

#[test]
fn quota_detection_passes_on_quota() {
    checks::common_quota_detection(&failure(ErrorKind::Quota));
}

#[test]
#[should_panic(
    expected = "common.quota_detection: `error_quota` gave an Upstream error: upstream said no, not a Quota error"
)]
fn quota_detection_panics_on_another_kind() {
    checks::common_quota_detection(&failure(ErrorKind::Upstream));
}

#[test]
fn stream_passes_on_audio_that_comes_as_it_is_made() {
    let provider = ScriptedSpeech::new([vec![Beat::audio(b""), Beat::audio(b"RIFF")]]);

    run(checks::tts_stream(&provider, &case()));
}

#[test]
#[should_panic(expected = "tts.stream: the audio is empty")]
fn stream_panics_on_no_audio() {
    let provider = ScriptedSpeech::new([vec![Beat::audio(b"")]]);

    run(checks::tts_stream(&provider, &case()));
}

#[test]
#[should_panic(expected = "tts.stream: the call failed with")]
fn stream_panics_on_audio_that_breaks_off() {
    let provider =
        ScriptedSpeech::new([vec![Beat::audio(b"RIFF"), Beat::fail(ErrorKind::Transport)]]);

    run(checks::tts_stream(&provider, &case()));
}

#[test]
#[should_panic(expected = "tts.stream: the provider says that it streams")]
fn stream_as_unsupported_panics_on_a_provider_that_streams() {
    let provider = ScriptedSpeech::new([vec![Beat::audio(b"RIFF")]]);

    run(unsupported::tts_stream(&provider, &case()));
}
