//! Live tests of live transcription, through a relay: a clip goes to
//! Google at the speed of speech, as a microphone would send it.
//!
//! With `SPEAKMUX_RECORD=1` the first saves what Google said, without ids, as
//! the session that the conformance checks replay. The others save nothing.

use std::path::Path;

use speakmux_core::testkit::SttCase;

use super::super::tests::{gujarati_case, hindi_case, recordings, short_case};
use super::super::{BASE_URL, provider_at};
use super::{key_from_environment, recording_is_on};
use crate::live_transcription::transcribe;

async fn session(case: SttCase, keep: Option<&Path>) {
    let case = SttCase {
        model: "gemini-transcribe-live-1".to_owned(),
        ..case
    };
    transcribe(
        BASE_URL,
        provider_at,
        key_from_environment(),
        &case,
        true,
        keep,
    )
    .await;
}

/// `case` without its language.
fn unnamed(case: SttCase) -> SttCase {
    SttCase {
        language: String::new(),
        ..case
    }
}

#[tokio::test]
#[ignore = "calls the Gemini API"]
async fn live_stt_live() {
    let dir = recordings();
    session(short_case(), recording_is_on().then_some(&dir)).await;
}

#[tokio::test]
#[ignore = "calls the Gemini API"]
async fn live_stt_live_hindi_without_a_language() {
    session(unnamed(hindi_case()), None).await;
}

#[tokio::test]
#[ignore = "calls the Gemini API"]
async fn live_stt_live_gujarati() {
    session(gujarati_case(), None).await;
}
