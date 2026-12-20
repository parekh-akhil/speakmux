//! The cases of the live tests, run by the kit's checks against
//! hand-written answers: each names the fields Deepgram's request carries.

use speakmux_core::speech::SttProvider;
use speakmux_core::testkit::{checks, replay};

use super::{
    WAV, answer, documented_quota, gujarati_case, hindi_case, json_answer, listened, long_case,
    names_case, provider, short_case, speech_case, with_channel,
};

#[tokio::test]
async fn the_transcription_cases_carry_their_language_and_prompt_where_deepgram_reads_them() {
    let server = replay(&json_answer(200, &listened())).await;
    let deepgram = provider(&server);

    for case in [short_case(), hindi_case(), gujarati_case()] {
        checks::stt_language_hint(&deepgram, &case, Some(&server)).await;
    }
    checks::stt_prompt(&deepgram, &names_case(), Some(&server)).await;
    checks::stt_sync(&deepgram, &short_case()).await;
    checks::stt_confidence(&deepgram, &short_case()).await;
    checks::stt_verbose(&deepgram, &long_case()).await;
    checks::stt_word_timestamps(&deepgram, &long_case()).await;
}

#[tokio::test]
async fn the_detection_case_reads_the_language_deepgram_detected() {
    let detected = with_channel("detected_language", "hi".into());
    let server = replay(&json_answer(200, &detected)).await;

    checks::stt_language_detect(&provider(&server), &hindi_case()).await;
}

#[tokio::test]
async fn the_speech_case_carries_its_speed_and_asks_for_a_rate_deepgram_takes() {
    let case = speech_case();
    let wav = replay(&answer(200, &[("content-type", "audio/wav")], WAV)).await;
    checks::tts_speed(&provider(&wav), &case, Some(&wav)).await;
    checks::tts_voices(&provider(&wav), &case).await;

    let audio = answer(200, &[("content-type", "audio/x")], b"\x01\x02\x03\x04");
    let server = replay(&audio).await;
    let deepgram = provider(&server);
    checks::tts_format_pcm(&deepgram, &case).await;
    checks::tts_format_mp3(&deepgram, &case).await;
    checks::tts_format_opus(&deepgram, &case).await;
}

#[tokio::test]
async fn the_documented_rate_limit_answer_is_a_quota_error() {
    let server = replay(&documented_quota()).await;

    let quota = provider(&server).transcribe(short_case().request()).await;

    checks::common_quota_detection(&quota);
}
