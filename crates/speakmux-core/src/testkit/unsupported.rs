//! Checks for capabilities a provider lists as unsupported.
//!
//! Each makes the call that needs the capability against a
//! [`silent`](super::silent) server and panics unless the provider answers
//! with an [`ErrorKind::UnsupportedCapability`] error before sending
//! anything. A provider must refuse what it cannot do itself and not leave
//! the refusal to the vendor.
//!
//! [`tts_stream`] is the exception: a provider that cannot stream speaks all
//! the same, in a whole answer.
//!
//! There is a check for each capability that a request can ask for.
//! `stt.language_detect` and `stt.confidence` are about what an answer
//! holds, so no request asks for them and they have no check here.

use super::case::{SttCase, TtsCase};
use super::checks::{assert_case_has, describe, named, streamed};
use super::replay::ReplayServer;
use crate::speech::{
    AudioFormat, ErrorKind, LiveRequest, ProviderError, SttDetail, SttProvider, SttRequest,
    TtsProvider, TtsRequest, Turns,
};

/// `stt.language_hint`: a transcription that names a language is refused. A
/// case with an empty language fails.
pub async fn stt_language_hint(provider: &dyn SttProvider, case: &SttCase, server: &ReplayServer) {
    assert_case_has("stt.language_hint", "language", &case.language);
    let request = SttRequest {
        language: Some(case.language.clone()),
        ..case.request()
    };
    let result = provider.transcribe(request).await;
    assert_refused("stt.language_hint", &result, server);
}

/// `stt.prompt`: a transcription with a prompt is refused. A case with an
/// empty prompt fails.
pub async fn stt_prompt(provider: &dyn SttProvider, case: &SttCase, server: &ReplayServer) {
    assert_case_has("stt.prompt", "prompt", &case.prompt);
    let request = SttRequest {
        prompt: Some(case.prompt.clone()),
        ..case.request()
    };
    let result = provider.transcribe(request).await;
    assert_refused("stt.prompt", &result, server);
}

/// `stt.verbose`: a transcription asked for segments is refused.
pub async fn stt_verbose(provider: &dyn SttProvider, case: &SttCase, server: &ReplayServer) {
    let request = SttRequest {
        detail: SttDetail::Segments,
        ..case.request()
    };
    let result = provider.transcribe(request).await;
    assert_refused("stt.verbose", &result, server);
}

/// `stt.word_timestamps`: a transcription asked for words is refused.
pub async fn stt_word_timestamps(
    provider: &dyn SttProvider,
    case: &SttCase,
    server: &ReplayServer,
) {
    let request = SttRequest {
        detail: SttDetail::Words,
        ..case.request()
    };
    let result = provider.transcribe(request).await;
    assert_refused("stt.word_timestamps", &result, server);
}

/// `stt.live`: a live session is refused.
pub async fn stt_live(provider: &dyn SttProvider, case: &SttCase, server: &ReplayServer) {
    let result = provider.live(live_request(case)).await;
    assert_refused("stt.live", &result, server);
}

/// `stt.live_partials`: a provider that has no live sessions has no words
/// that may still change either.
pub async fn stt_live_partials(provider: &dyn SttProvider, case: &SttCase, server: &ReplayServer) {
    let result = provider.live(live_request(case)).await;
    assert_refused("stt.live_partials", &result, server);
}

fn live_request(case: &SttCase) -> LiveRequest {
    LiveRequest {
        model: case.model.clone(),
        language: Some(case.language.clone()).filter(|language| !language.is_empty()),
        prompt: None,
        sample_rate: 16_000,
        turns: Turns::Committed,
    }
}

/// `tts.format_wav`: a synthesis asked for WAV is refused.
pub async fn tts_format_wav(provider: &dyn TtsProvider, case: &TtsCase, server: &ReplayServer) {
    format_refused("tts.format_wav", provider, case, AudioFormat::Wav, server).await;
}

/// `tts.format_mp3`: a synthesis asked for MP3 is refused.
pub async fn tts_format_mp3(provider: &dyn TtsProvider, case: &TtsCase, server: &ReplayServer) {
    format_refused("tts.format_mp3", provider, case, AudioFormat::Mp3, server).await;
}

/// `tts.format_opus`: a synthesis asked for Opus is refused.
pub async fn tts_format_opus(provider: &dyn TtsProvider, case: &TtsCase, server: &ReplayServer) {
    format_refused("tts.format_opus", provider, case, AudioFormat::Opus, server).await;
}

/// `tts.format_pcm`: a synthesis asked for 16-bit PCM at the sample rate
/// [`TtsCase::pcm_sample_rate`] names is refused.
pub async fn tts_format_pcm(provider: &dyn TtsProvider, case: &TtsCase, server: &ReplayServer) {
    format_refused("tts.format_pcm", provider, case, case.pcm(), server).await;
}

/// `tts.stream`: a synthesis asked for as it is made is a whole answer, and
/// says so.
pub async fn tts_stream(provider: &dyn TtsProvider, case: &TtsCase) {
    let (as_made, _, audio) = streamed("tts.stream", provider, case).await;
    assert!(!as_made, "tts.stream: the provider says that it streams");
    assert!(audio > 0, "tts.stream: the audio is empty");
}

/// `tts.voices`: asking for the voice list of the case's model is refused.
pub async fn tts_voices(provider: &dyn TtsProvider, case: &TtsCase, server: &ReplayServer) {
    let result = provider.voices(&case.model).await;
    assert_refused("tts.voices", &result, server);
}

/// `tts.speed`: a synthesis with a speed is refused.
pub async fn tts_speed(provider: &dyn TtsProvider, case: &TtsCase, server: &ReplayServer) {
    let request = TtsRequest {
        speed: Some(case.speed),
        ..case.request()
    };
    let result = provider.synthesize(request).await;
    assert_refused("tts.speed", &result, server);
}

async fn format_refused(
    capability: &str,
    provider: &dyn TtsProvider,
    case: &TtsCase,
    format: AudioFormat,
    server: &ReplayServer,
) {
    let request = TtsRequest {
        format,
        ..case.request()
    };
    let result = provider.synthesize(request).await;
    assert_refused(capability, &result, server);
}

fn assert_refused<T>(capability: &str, result: &Result<T, ProviderError>, server: &ReplayServer) {
    let expected = ErrorKind::UnsupportedCapability;
    match result {
        Ok(_) => {
            panic!("{capability}: the call succeeded, but the capability is listed as unsupported")
        }
        Err(error) if error.kind() != expected => panic!(
            "{capability}: the call gave {}, not {}",
            describe(error),
            named(expected)
        ),
        Err(_) => {}
    }
    assert!(
        server.last_request().is_none(),
        "{capability}: a request was sent before the capability was refused"
    );
}
