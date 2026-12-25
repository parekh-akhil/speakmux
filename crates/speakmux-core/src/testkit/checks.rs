//! One check per capability. Each makes the call the capability is about and
//! panics, naming the capability, when its contract is broken.
//!
//! A check takes the provider and a case, so the replayed conformance tests
//! and a provider's live tests can run the same check. Three contracts are
//! about the request and not the answer (`stt.language_hint`, `stt.prompt`
//! and `tts.speed`). Their checks also take the replay server, when there is
//! one, and look at the request it received: the value must be in the request
//! field the case names, or in any field when the case names none. Against a
//! live provider, pass `None` and only the answer is checked.

use std::collections::BTreeSet;

use super::case::{SttCase, TtsCase};
pub use super::checks_live::{stt_live, stt_live_partials, stt_live_spoken};
use super::replay::{ReplayServer, Sent};
use crate::speech::{
    AudioFormat, ErrorKind, ProviderError, Speech, SttDetail, SttProvider, SttRequest, Transcript,
    TtsProvider, TtsRequest,
};

/// `stt.sync`: a plain transcription returns non-empty text.
pub async fn stt_sync(provider: &dyn SttProvider, case: &SttCase) {
    let transcript = transcribe("stt.sync", provider, case.request()).await;
    assert_has_text("stt.sync", &transcript);
}

/// `stt.language_hint`: a transcription that names the clip's language
/// returns non-empty text, and the request carried that language in the
/// field [`SttCase::language_field`] names. A case with an empty language
/// fails.
pub async fn stt_language_hint(
    provider: &dyn SttProvider,
    case: &SttCase,
    replayed: Option<&ReplayServer>,
) {
    assert_case_has("stt.language_hint", "language", &case.language);
    let request = SttRequest {
        language: Some(case.language.clone()),
        ..case.request()
    };
    let transcript = transcribe("stt.language_hint", provider, request).await;
    assert_carried(
        "stt.language_hint",
        replayed,
        &format!("the language `{}`", case.language),
        case.language_field.as_deref(),
        &Sent::Text(&case.language),
    );
    assert_has_text("stt.language_hint", &transcript);
}

/// `stt.language_detect`: a transcription that names no language returns the
/// language the provider detected.
pub async fn stt_language_detect(provider: &dyn SttProvider, case: &SttCase) {
    let transcript = transcribe("stt.language_detect", provider, case.request()).await;
    let detected = transcript
        .language
        .is_some_and(|language| !language.trim().is_empty());
    assert!(detected, "stt.language_detect: no language was returned");
}

/// `stt.prompt`: a transcription with a prompt succeeds, and the request
/// carried the prompt in the field [`SttCase::prompt_field`] names. A case
/// with an empty prompt fails.
pub async fn stt_prompt(
    provider: &dyn SttProvider,
    case: &SttCase,
    replayed: Option<&ReplayServer>,
) {
    assert_case_has("stt.prompt", "prompt", &case.prompt);
    let request = SttRequest {
        prompt: Some(case.prompt.clone()),
        ..case.request()
    };
    transcribe("stt.prompt", provider, request).await;
    assert_carried(
        "stt.prompt",
        replayed,
        "the prompt",
        case.prompt_field.as_deref(),
        &Sent::Text(&case.prompt),
    );
}

/// `stt.verbose`: a transcription asked for segments returns at least one,
/// their times do not decrease, and the clip's duration is given.
pub async fn stt_verbose(provider: &dyn SttProvider, case: &SttCase) {
    let request = SttRequest {
        detail: SttDetail::Segments,
        ..case.request()
    };
    let transcript = transcribe("stt.verbose", provider, request).await;
    assert!(
        !transcript.segments.is_empty(),
        "stt.verbose: no segments were returned"
    );
    let times = transcript
        .segments
        .iter()
        .map(|span| (span.start, span.end));
    assert!(
        times_do_not_decrease(times),
        "stt.verbose: the segment times decrease"
    );
    assert!(
        transcript.duration_seconds.is_some(),
        "stt.verbose: no duration was returned"
    );
}

/// `stt.word_timestamps`: a transcription asked for words returns at least
/// one, and their times do not decrease.
pub async fn stt_word_timestamps(provider: &dyn SttProvider, case: &SttCase) {
    let request = SttRequest {
        detail: SttDetail::Words,
        ..case.request()
    };
    let transcript = transcribe("stt.word_timestamps", provider, request).await;
    assert!(
        !transcript.words.is_empty(),
        "stt.word_timestamps: no words were returned"
    );
    let times = transcript.words.iter().map(|word| (word.start, word.end));
    assert!(
        times_do_not_decrease(times),
        "stt.word_timestamps: the word times decrease"
    );
}

/// `stt.confidence`: a plain transcription returns a confidence score within
/// 0 to 1.
pub async fn stt_confidence(provider: &dyn SttProvider, case: &SttCase) {
    let transcript = transcribe("stt.confidence", provider, case.request()).await;
    let Some(confidence) = transcript.confidence else {
        panic!("stt.confidence: no confidence was returned");
    };
    assert!(
        (0.0..=1.0).contains(&confidence),
        "stt.confidence: the confidence {confidence} is not within 0 to 1"
    );
}

/// `tts.synthesis`: a plain synthesis returns non-empty audio.
pub async fn tts_synthesis(provider: &dyn TtsProvider, case: &TtsCase) {
    let speech = synthesize("tts.synthesis", provider, case.request()).await;
    assert_has_audio("tts.synthesis", &speech);
}

/// `tts.format_wav`: a synthesis asked for WAV returns audio that starts with
/// `RIFF` and holds `WAVE` at byte 8.
pub async fn tts_format_wav(provider: &dyn TtsProvider, case: &TtsCase) {
    let request = TtsRequest {
        format: AudioFormat::Wav,
        ..case.request()
    };
    let speech = synthesize("tts.format_wav", provider, request).await;
    let audio = speech.audio.as_ref();
    assert!(
        audio.starts_with(b"RIFF") && audio.get(8..12) == Some(b"WAVE".as_slice()),
        "tts.format_wav: the audio is not a RIFF WAVE file"
    );
}

/// `tts.format_mp3`: a synthesis asked for MP3 says it returned MP3, and the
/// audio is not empty.
pub async fn tts_format_mp3(provider: &dyn TtsProvider, case: &TtsCase) {
    format_comes_back("tts.format_mp3", provider, case, AudioFormat::Mp3).await;
}

/// `tts.format_opus`: a synthesis asked for Opus says it returned Opus, and
/// the audio is not empty.
pub async fn tts_format_opus(provider: &dyn TtsProvider, case: &TtsCase) {
    format_comes_back("tts.format_opus", provider, case, AudioFormat::Opus).await;
}

/// `tts.format_pcm`: a synthesis asked for 16-bit PCM at the sample rate
/// [`TtsCase::pcm_sample_rate`] names says it returned that, and the audio is
/// not empty.
pub async fn tts_format_pcm(provider: &dyn TtsProvider, case: &TtsCase) {
    format_comes_back("tts.format_pcm", provider, case, case.pcm()).await;
}

/// `tts.stream`: a synthesis asked for as it is made gives audio in the
/// format asked for, says that it comes as it is made, and ends well.
pub async fn tts_stream(provider: &dyn TtsProvider, case: &TtsCase) {
    let (as_made, format, audio) = streamed("tts.stream", provider, case).await;
    assert!(
        as_made,
        "tts.stream: the provider waits for the whole answer"
    );
    assert_eq!(
        format, case.format,
        "tts.stream: the audio is not in the format asked for"
    );
    assert!(audio > 0, "tts.stream: the audio is empty");
}

/// The speech of `case`, asked for as it is made and read to its end:
/// whether it says that it comes so, its format and its length in bytes.
pub(super) async fn streamed(
    capability: &str,
    provider: &dyn TtsProvider,
    case: &TtsCase,
) -> (bool, AudioFormat, usize) {
    let failed = |error: ProviderError| -> ! {
        panic!("{capability}: the call failed with {}", describe(&error))
    };
    let mut stream = match provider.stream(case.request()).await {
        Ok(stream) => stream,
        Err(error) => failed(error),
    };
    let mut length = 0;
    loop {
        match stream.audio.next().await {
            Ok(Some(piece)) => length += piece.len(),
            Ok(None) => return (stream.as_made, stream.format, length),
            Err(error) => failed(error),
        }
    }
}

/// `tts.voices`: the voice list of the case's model is not empty and no id
/// appears twice.
pub async fn tts_voices(provider: &dyn TtsProvider, case: &TtsCase) {
    let voices = match provider.voices(&case.model).await {
        Ok(voices) => voices,
        Err(error) => panic!("tts.voices: the call failed with {}", describe(&error)),
    };
    assert!(!voices.is_empty(), "tts.voices: the voice list is empty");
    let mut ids = BTreeSet::new();
    for voice in &voices {
        assert!(
            ids.insert(voice.id.as_str()),
            "tts.voices: the voice id `{}` appears more than once",
            voice.id
        );
    }
}

/// `tts.speed`: a synthesis with a speed returns non-empty audio, and the
/// request carried the speed in the field [`TtsCase::speed_field`] names.
pub async fn tts_speed(
    provider: &dyn TtsProvider,
    case: &TtsCase,
    replayed: Option<&ReplayServer>,
) {
    let request = TtsRequest {
        speed: Some(case.speed),
        ..case.request()
    };
    let speech = synthesize("tts.speed", provider, request).await;
    assert_carried(
        "tts.speed",
        replayed,
        &format!("the speed {}", case.speed),
        case.speed_field.as_deref(),
        &Sent::Number(f64::from(case.speed)),
    );
    assert_has_audio("tts.speed", &speech);
}

/// `common.error_mapping`: the answer to a rejected key (the recording
/// `error_auth`) is an `Auth` error, and the answer to a malformed request
/// (the recording `error_bad_request`) is an `InvalidRequest` error.
pub fn common_error_mapping<A, B>(
    auth: &Result<A, ProviderError>,
    bad_request: &Result<B, ProviderError>,
) {
    assert_kind("common.error_mapping", "error_auth", auth, ErrorKind::Auth);
    assert_kind(
        "common.error_mapping",
        "error_bad_request",
        bad_request,
        ErrorKind::InvalidRequest,
    );
}

/// `common.quota_detection`: the answer to an exhausted quota or a rate limit
/// (the recording `error_quota`) is a `Quota` error.
pub fn common_quota_detection<T>(quota: &Result<T, ProviderError>) {
    assert_kind(
        "common.quota_detection",
        "error_quota",
        quota,
        ErrorKind::Quota,
    );
}

/// An error as a failure message shows it: `an Auth error: <message>`.
pub(super) fn describe(error: &ProviderError) -> String {
    format!("{}: {error}", named(error.kind()))
}

/// A kind with its article: `an Auth error`, `a Quota error`.
pub(super) fn named(kind: ErrorKind) -> String {
    let article = match kind {
        ErrorKind::Quota | ErrorKind::Timeout | ErrorKind::Transport => "a",
        ErrorKind::Auth
        | ErrorKind::UnsupportedCapability
        | ErrorKind::UnsupportedLanguage
        | ErrorKind::UnsupportedFormat
        | ErrorKind::InputTooLarge
        | ErrorKind::InvalidRequest
        | ErrorKind::InvalidResponse
        | ErrorKind::Upstream => "an",
    };
    format!("{article} {kind:?} error")
}

async fn transcribe(
    capability: &str,
    provider: &dyn SttProvider,
    request: SttRequest,
) -> Transcript {
    match provider.transcribe(request).await {
        Ok(transcript) => transcript,
        Err(error) => panic!("{capability}: the call failed with {}", describe(&error)),
    }
}

async fn synthesize(capability: &str, provider: &dyn TtsProvider, request: TtsRequest) -> Speech {
    match provider.synthesize(request).await {
        Ok(speech) => speech,
        Err(error) => panic!("{capability}: the call failed with {}", describe(&error)),
    }
}

async fn format_comes_back(
    capability: &str,
    provider: &dyn TtsProvider,
    case: &TtsCase,
    format: AudioFormat,
) {
    let request = TtsRequest {
        format,
        ..case.request()
    };
    let speech = synthesize(capability, provider, request).await;
    assert!(
        speech.format == format,
        "{capability}: the returned format is {:?}, not {format:?}",
        speech.format
    );
    assert_has_audio(capability, &speech);
}

fn assert_has_text(capability: &str, transcript: &Transcript) {
    assert!(
        !transcript.text.trim().is_empty(),
        "{capability}: the transcript text is empty"
    );
}

fn assert_has_audio(capability: &str, speech: &Speech) {
    assert!(!speech.audio.is_empty(), "{capability}: the audio is empty");
}

fn assert_kind<T>(
    capability: &str,
    recording: &str,
    result: &Result<T, ProviderError>,
    expected: ErrorKind,
) {
    let found = match result {
        Ok(_) => "a success".to_owned(),
        Err(error) if error.kind() == expected => return,
        Err(error) => describe(error),
    };
    panic!(
        "{capability}: `{recording}` gave {found}, not {}",
        named(expected)
    );
}

/// Panics when a case has nothing to send for the value a check is about.
pub(super) fn assert_case_has(capability: &str, what: &str, value: &str) {
    assert!(
        !value.trim().is_empty(),
        "{capability}: the case's {what} is empty, so there is nothing to send"
    );
}

/// Panics unless the last request `replayed` saw carried `sent`, in `field`
/// when one is named. No request at all fails; no server passes.
fn assert_carried(
    capability: &str,
    replayed: Option<&ReplayServer>,
    what: &str,
    field: Option<&str>,
    sent: &Sent<'_>,
) {
    let Some(server) = replayed else { return };
    let carried = server
        .last_request()
        .is_some_and(|seen| seen.carries(field, sent));
    let place = field.map_or_else(String::new, |field| format!(" in the field `{field}`"));
    assert!(
        carried,
        "{capability}: the request did not carry {what}{place}"
    );
}

/// Whether every span ends no earlier than it starts and starts no earlier
/// than the span before it. A time that is not a number fails.
fn times_do_not_decrease(spans: impl Iterator<Item = (f64, f64)>) -> bool {
    let mut earliest = f64::NEG_INFINITY;
    for (start, end) in spans {
        let ordered = start >= earliest && end >= start;
        if !ordered {
            return false;
        }
        earliest = start;
    }
    true
}
