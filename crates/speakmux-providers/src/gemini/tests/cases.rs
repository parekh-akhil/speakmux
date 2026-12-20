//! The cases of the live tests, run by the kit's checks against
//! hand-written answers: each names the fields Gemini's request carries.

use speakmux_core::speech::SttProvider;
use speakmux_core::testkit::{checks, replay};

use super::{
    WAV, clips, documented_quota, json_answer, long_case, names_case, provider, short_case,
    speech_case, speech_cases, spoken, transcribed,
};

/// Raw PCM samples, which do not start as a WAV file does.
const PCM: &[u8] = &[0, 0, 1, 0, 2, 0, 3, 0];

#[tokio::test]
async fn the_transcription_cases_carry_their_language_and_prompt_where_gemini_reads_them() {
    let server = replay(&json_answer(200, &transcribed())).await;
    let gemini = provider(&server);

    for (case, _) in clips() {
        checks::stt_language_hint(&gemini, &case, Some(&server)).await;
    }
    checks::stt_prompt(&gemini, &names_case(), Some(&server)).await;
    checks::stt_sync(&gemini, &short_case()).await;
    checks::stt_word_timestamps(&gemini, &long_case()).await;
}

#[tokio::test]
async fn every_speech_case_is_asked_for_as_wav_and_the_voice_list_is_fixed() {
    let server = replay(&json_answer(200, &spoken(WAV))).await;
    let gemini = provider(&server);

    for (case, _) in speech_cases() {
        checks::tts_synthesis(&gemini, &case).await;
        checks::tts_format_wav(&gemini, &case).await;
    }
    checks::tts_voices(&gemini, &speech_case()).await;
}

#[tokio::test]
async fn every_speech_case_can_be_asked_for_as_pcm_at_the_rate_of_the_kit() {
    let server = replay(&json_answer(200, &spoken(PCM))).await;
    let gemini = provider(&server);

    for (case, _) in speech_cases() {
        checks::tts_format_pcm(&gemini, &case).await;
    }
}

#[tokio::test]
async fn the_documented_rate_limit_answer_is_a_quota_error() {
    let server = replay(&documented_quota()).await;

    let quota = provider(&server).transcribe(short_case().request()).await;

    checks::common_quota_detection(&quota);
}
