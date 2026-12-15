//! What Groq's recorded answers hold once the adapter has read them, and what
//! the files in `recordings/` must never hold.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::time::Duration;

use speakmux_core::speech::{
    AudioFormat, ErrorKind, ProviderError, SttDetail, SttProvider, SttRequest, Transcript,
    TtsField, TtsProvider, TtsRequest,
};
use speakmux_core::testkit::{Recording, load, replay_from, silent, test_context};
use url::Url;

use super::super::scrub::searched;
use super::super::{BASE_URL, OUTPUT_FORMATS, lacking, provider, provider_at};
use super::{
    ARABIC_SPEECH_MODEL, ENGLISH_SPEECH_MODEL, MODEL, documented_quota, hindi_case,
    hindi_recordings, long_case, recordings, short_case, speech_case,
};

/// What the adapter makes of the recording `name` in `dir`, asked with
/// `request`.
async fn replayed(
    dir: &Path,
    name: &str,
    request: SttRequest,
) -> Result<Transcript, ProviderError> {
    let server = replay_from(dir, name).await;
    server.provider(provider_at).transcribe(request).await
}

fn with_detail(request: SttRequest, detail: SttDetail) -> SttRequest {
    SttRequest { detail, ..request }
}

/// Every recording in `dir` and the folders below it: the file that
/// describes it, as it is on disk, and the recording.
///
/// # Panics
///
/// Panics when a folder holds a file that is not one of the two files of a
/// recording, so that no file escapes the search.
fn recorded(dir: &Path) -> Vec<(String, Vec<u8>, Recording)> {
    let mut found = Vec::new();
    let (mut files, mut described) = (0, 0);
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(recorded(&path));
            continue;
        }
        files += 1;
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            let name = path.file_stem().unwrap().to_str().unwrap();
            let description = fs::read(&path).unwrap();
            found.push((
                path.display().to_string(),
                description,
                load(dir, name).unwrap(),
            ));
            described += 1;
        }
    }
    assert_eq!(files, 2 * described, "{}", dir.display());
    found
}

fn holds(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[test]
fn the_base_url_is_a_url_and_the_provider_builds() {
    let base_url = Url::parse(BASE_URL).unwrap();

    assert_eq!(base_url.scheme(), "https");
    assert_eq!(base_url.host_str(), Some("api.groq.com"));
    assert_eq!(base_url.path(), "/openai/v1");
    assert!(provider(test_context()).is_ok());
}

/// The ids and languages of the voices the provider lists for `model`.
async fn listed(model: &str) -> Vec<(String, Vec<String>)> {
    let server = silent().await;
    let voices = server.provider(provider_at).voices(model).await.unwrap();
    assert!(server.last_request().is_none());
    voices
        .into_iter()
        .map(|voice| (voice.id, voice.languages))
        .collect()
}

fn speaking(language: &str, ids: [&str; 6]) -> Vec<(String, Vec<String>)> {
    ids.map(|id| (id.to_owned(), vec![language.to_owned()]))
        .to_vec()
}

#[tokio::test]
async fn each_model_lists_its_own_documented_voices_and_none_of_the_other() {
    let english = listed(ENGLISH_SPEECH_MODEL).await;
    let arabic = listed(ARABIC_SPEECH_MODEL).await;

    assert_eq!(
        english,
        speaking(
            "en",
            ["autumn", "diana", "hannah", "austin", "daniel", "troy"]
        )
    );
    assert_eq!(
        arabic,
        speaking(
            "ar",
            ["abdullah", "fahad", "sultan", "lulwa", "noura", "aisha"]
        )
    );
    for voice in &english {
        assert!(!arabic.contains(voice), "{voice:?} is in both lists");
    }
}

#[tokio::test]
async fn a_model_that_is_not_a_speech_model_of_groq_has_no_voices() {
    for model in [MODEL, "canopylabs/orpheus-v1", "playai-tts", ""] {
        assert_eq!(listed(model).await, [], "`{model}`");
    }
}

#[tokio::test]
async fn the_recorded_plain_answer_is_the_spoken_sentence_and_names_no_language() {
    let request = short_case(MODEL).request();

    let transcript = replayed(&recordings(), "stt_sync", request).await.unwrap();

    assert_eq!(
        transcript.text.trim(),
        "What is the weather in Mumbai today?"
    );
    assert_eq!(transcript.language, None);
    assert_eq!(transcript.duration_seconds, None);
}

#[tokio::test]
async fn the_recorded_hindi_answer_is_written_in_devanagari() {
    let case = hindi_case();
    let request = SttRequest {
        language: Some(case.language.clone()),
        ..case.request()
    };

    let transcript = replayed(&hindi_recordings(), "stt_language_hint", request)
        .await
        .unwrap();

    let devanagari = transcript
        .text
        .chars()
        .filter(|letter| ('\u{900}'..='\u{97f}').contains(letter))
        .count();
    assert!(devanagari >= 10, "{}", transcript.text);
}

#[tokio::test]
async fn the_recorded_verbose_answer_has_a_language_a_duration_and_a_segment() {
    let request = with_detail(long_case().request(), SttDetail::Segments);

    let transcript = replayed(&recordings(), "stt_verbose", request)
        .await
        .unwrap();

    assert_eq!(transcript.language.as_deref(), Some("English"));
    assert_eq!(transcript.duration_seconds, Some(12.629_312_512));
    assert_eq!(transcript.segments.len(), 1);
    assert_eq!(transcript.segments[0].start, 0.0);
    assert_eq!(transcript.segments[0].end, 12.62);
    assert!(transcript.text.contains("speech recognition"));
    let segment = &transcript.segments[0];
    assert_eq!(segment.seek, Some(0));
    let tokens = segment.tokens.as_deref().unwrap();
    assert_eq!((tokens.len(), tokens[0], tokens[26]), (27, 50365, 50996));
    assert_eq!(segment.temperature, Some(0.0));
    assert_eq!(segment.avg_logprob, Some(-0.102_424_376));
    assert_eq!(segment.compression_ratio, Some(1.383_928_5));
    assert_eq!(segment.no_speech_prob, Some(0.000_021_636_486));
}

#[tokio::test]
async fn the_recorded_word_timings_cover_every_word_in_order() {
    let request = with_detail(long_case().request(), SttDetail::Words);

    let transcript = replayed(&recordings(), "stt_word_timestamps", request)
        .await
        .unwrap();

    let spoken: Vec<&str> = transcript.text.split_whitespace().collect();
    let timed: Vec<&str> = transcript.words.iter().map(|w| w.word.as_str()).collect();
    assert_eq!(timed, spoken);
    assert_eq!(transcript.words.len(), 25);
    assert_eq!(transcript.words[0].start, 0.48);
    assert_eq!(transcript.words[24].end, 12.2);
    assert_eq!(transcript.segments.len(), 1);
    assert_eq!(transcript.segments[0].seek, Some(0));
    assert_eq!(
        transcript.segments[0].no_speech_prob,
        Some(0.000_021_636_486)
    );
}

#[tokio::test]
async fn the_recorded_errors_keep_groqs_status_and_message() {
    let request = || short_case(MODEL).request();

    let auth = replayed(&recordings(), "error_auth", request())
        .await
        .unwrap_err();
    let missing = replayed(&recordings(), "error_bad_request", request())
        .await
        .unwrap_err();

    assert_eq!(auth.kind(), ErrorKind::Auth);
    assert_eq!(auth.status(), Some(401));
    assert_eq!(auth.to_string(), "Invalid API Key");
    assert_eq!(missing.kind(), ErrorKind::InvalidRequest);
    assert_eq!(missing.status(), Some(404));
    assert!(missing.to_string().contains("does not exist"), "{missing}");
}

#[tokio::test]
async fn the_quota_recording_is_the_documented_answer_and_carries_its_wait() {
    let recorded = load(&recordings(), "error_quota").unwrap();

    let error = replayed(&recordings(), "error_quota", short_case(MODEL).request())
        .await
        .unwrap_err();

    assert_eq!(recorded, documented_quota());
    assert_eq!(error.kind(), ErrorKind::Quota);
    assert_eq!(error.status(), Some(429));
    assert_eq!(error.retry_after(), Some(Duration::from_secs(2)));
    assert!(error.is_retryable());
}

#[tokio::test]
async fn the_recorded_speech_is_mono_16_bit_wav_at_24000_hz() {
    let server = replay_from(&recordings(), "tts_synthesis").await;

    let speech = server
        .provider(provider_at)
        .synthesize(speech_case().request())
        .await
        .unwrap();

    let audio = speech.audio.as_ref();
    let number = |at: usize, length: usize| {
        let mut bytes = [0; 4];
        bytes[..length].copy_from_slice(&audio[at..at + length]);
        u32::from_le_bytes(bytes)
    };
    assert_eq!(speech.format, AudioFormat::Wav);
    assert_eq!(&audio[..4], b"RIFF");
    assert_eq!(&audio[8..16], b"WAVEfmt ");
    assert_eq!(number(20, 2), 1, "the encoding is not PCM");
    assert_eq!(number(22, 2), 1, "channels");
    assert_eq!(number(24, 4), 24_000, "samples in a second");
    assert_eq!(number(34, 2), 16, "bits in a sample");
    // Groq streams the answer, so both lengths in the file say "not known".
    assert_eq!(number(4, 4), u32::MAX);
    assert_eq!(&audio[70..74], b"data");
    assert_eq!(number(74, 4), u32::MAX);
    // Just under two seconds of samples, two bytes each.
    assert_eq!(audio.len() - 78, 2 * 47_996);
}

#[test]
fn wav_is_the_one_output_format_groq_is_not_said_to_lack() {
    let returned: Vec<AudioFormat> = OUTPUT_FORMATS
        .into_iter()
        .filter(|format| lacking(*format).is_none())
        .collect();
    let names: BTreeSet<&str> = OUTPUT_FORMATS.iter().map(AudioFormat::extension).collect();

    assert_eq!(returned, [AudioFormat::Wav]);
    assert_eq!(
        names.len(),
        OUTPUT_FORMATS.len(),
        "a format is listed twice"
    );
}

#[tokio::test]
async fn every_output_format_but_wav_is_refused_and_nothing_is_sent() {
    let server = silent().await;
    let provider = server.provider(provider_at);
    // PCM at a rate other than the listed one is refused in the same way.
    let another_rate = AudioFormat::Pcm16 {
        sample_rate: 48_000,
    };
    let others: Vec<AudioFormat> = OUTPUT_FORMATS
        .into_iter()
        .chain([another_rate])
        .filter(|format| lacking(*format).is_some())
        .collect();
    assert_eq!(others.len(), OUTPUT_FORMATS.len());

    for format in others {
        let request = TtsRequest {
            format,
            ..speech_case().request()
        };

        let error = provider.synthesize(request).await.unwrap_err();

        assert_eq!(error.kind(), ErrorKind::UnsupportedCapability, "{format:?}");
    }
    assert!(server.last_request().is_none());
}

#[tokio::test]
async fn a_speaking_speed_other_than_1_is_refused_and_nothing_is_sent() {
    let server = silent().await;
    let provider = server.provider(provider_at);

    for speed in [0.5, 1.25, 2.0] {
        let request = TtsRequest {
            speed: Some(speed),
            ..speech_case().request()
        };

        let error = provider.synthesize(request).await.unwrap_err();

        assert_eq!(error.kind(), ErrorKind::UnsupportedCapability, "{speed}");
        assert_eq!(error.code(), "unsupported_capability");
        assert!(!error.is_retryable(), "{speed}");
    }
    assert!(server.last_request().is_none());
}

#[tokio::test]
async fn a_speaking_speed_of_1_is_synthesized_and_no_speed_is_sent_to_groq() {
    let server = replay_from(&recordings(), "tts_synthesis").await;
    let request = TtsRequest {
        speed: Some(1.0),
        ..speech_case().request()
    };

    let speech = server
        .provider(provider_at)
        .synthesize(request)
        .await
        .unwrap();

    assert!(!speech.audio.is_empty());
    let sent = server.last_request().unwrap().fields();
    assert!(sent.iter().all(|(name, _)| name != "speed"), "{sent:?}");
}

#[tokio::test]
async fn instructions_are_not_sent_to_groq_and_are_listed_as_ignored() {
    let server = replay_from(&recordings(), "tts_synthesis").await;
    let request = TtsRequest {
        instructions: Some("Speak softly.".into()),
        ..speech_case().request()
    };

    let speech = server
        .provider(provider_at)
        .synthesize(request)
        .await
        .unwrap();

    assert!(!speech.audio.is_empty());
    assert_eq!(speech.ignored, [TtsField::Instructions]);
    let sent = server.last_request().unwrap().fields();
    assert!(
        sent.iter().all(|(name, _)| name != "instructions"),
        "{sent:?}"
    );
}

/// A key, an organisation id and an address are looked for in the file that
/// describes a recording and in what is searched of its body: all of a text
/// body, and of a WAV file every chunk but the format and the samples.
#[test]
fn no_recording_holds_a_key_an_organisation_an_address_or_a_request_id() {
    let recorded = recorded(&recordings());
    assert!(recorded.len() >= 11, "{} recordings", recorded.len());

    for (file, description, recording) in recorded {
        let body = searched(&recording).unwrap();
        for content in [description.as_slice(), body.as_ref()] {
            for forbidden in ["gsk_", "org_", "@"] {
                assert!(!holds(content, forbidden.as_bytes()), "{file}: {forbidden}");
            }
            let text = String::from_utf8_lossy(content);
            for id in text.split("req_").skip(1) {
                let digits: String = id.chars().take_while(char::is_ascii_alphanumeric).collect();
                assert!(digits.chars().all(|digit| digit == '0'), "{file}: {digits}");
            }
        }
    }
}
