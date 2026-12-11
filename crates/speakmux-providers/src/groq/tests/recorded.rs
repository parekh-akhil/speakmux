//! What Groq's recorded answers hold once the adapter has read them, and what
//! the files in `recordings/` must never hold.

use std::fs;
use std::path::Path;
use std::time::Duration;

use speakmux_core::speech::{
    ErrorKind, ProviderError, SttDetail, SttProvider, SttRequest, Transcript, TtsProvider,
};
use speakmux_core::testkit::{load, replay_from, silent, test_context};
use url::Url;

use super::super::live::documented_quota;
use super::super::{BASE_URL, provider, provider_at};
use super::{MODEL, hindi_case, hindi_recordings, long_case, recordings, short_case};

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

/// Every file in `dir` and the folders below it, with its content.
fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files(&path));
        } else {
            found.push((path.display().to_string(), fs::read(&path).unwrap()));
        }
    }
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

#[tokio::test]
async fn the_voice_list_holds_the_documented_voices_of_both_models() {
    let server = silent().await;

    let voices = server
        .provider(provider_at)
        .voices("canopylabs/orpheus-v1-english")
        .await
        .unwrap();

    let speaking = |language: &str| -> Vec<&str> {
        voices
            .iter()
            .filter(|voice| voice.languages == [language])
            .map(|voice| voice.id.as_str())
            .collect()
    };
    assert_eq!(voices.len(), 12);
    assert_eq!(
        speaking("en"),
        ["autumn", "diana", "hannah", "austin", "daniel", "troy"]
    );
    assert_eq!(
        speaking("ar"),
        ["abdullah", "fahad", "sultan", "lulwa", "noura", "aisha"]
    );
    assert!(server.last_request().is_none());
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

#[test]
fn no_recording_holds_a_key_an_organisation_an_address_or_a_request_id() {
    let recorded = files(&recordings());
    assert!(recorded.len() >= 16, "{} files", recorded.len());

    for (file, content) in recorded {
        for forbidden in ["gsk_", "org_", "@"] {
            assert!(
                !holds(&content, forbidden.as_bytes()),
                "{file}: {forbidden}"
            );
        }
        let text = String::from_utf8_lossy(&content);
        for id in text.split("req_").skip(1) {
            let digits: String = id.chars().take_while(char::is_ascii_alphanumeric).collect();
            assert!(digits.chars().all(|digit| digit == '0'), "{file}: {digits}");
        }
    }
}
