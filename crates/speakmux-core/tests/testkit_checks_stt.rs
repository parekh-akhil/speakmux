//! The conformance kit: the speech-to-text checks pass on a good transcript
//! and panic on one that breaks the capability's contract.
#![cfg(feature = "testkit")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Mutex;

use async_trait::async_trait;
use bytes::Bytes;
use speakmux_core::speech::{
    AudioFormat, AudioInput, ErrorKind, ProviderError, Segment, SttDetail, SttProvider, SttRequest,
    Transcript, Word,
};
use speakmux_core::testkit::{DEFAULT_PROMPT, SttCase, checks, run, silent};

/// A provider that sends nothing and always gives the same answer.
struct Fixed {
    answer: Result<Transcript, ProviderError>,
    asked: Mutex<Option<SttRequest>>,
}

impl Fixed {
    fn new(answer: Result<Transcript, ProviderError>) -> Self {
        Self {
            answer,
            asked: Mutex::new(None),
        }
    }

    fn good() -> Self {
        Self::new(Ok(transcript()))
    }

    fn asked(&self) -> SttRequest {
        self.asked.lock().unwrap().clone().unwrap()
    }
}

#[async_trait]
impl SttProvider for Fixed {
    async fn transcribe(&self, request: SttRequest) -> Result<Transcript, ProviderError> {
        *self.asked.lock().unwrap() = Some(request);
        self.answer.clone()
    }
}

fn span(start: f64, end: f64) -> Segment {
    Segment {
        start,
        end,
        text: "hello".into(),
        ..Segment::default()
    }
}

fn word(start: f64, end: f64) -> Word {
    Word {
        start,
        end,
        word: "hello".into(),
    }
}

fn transcript() -> Transcript {
    Transcript {
        provider_requests: Vec::new(),
        text: "hello there".into(),
        language: Some("en".into()),
        duration_seconds: Some(1.5),
        segments: vec![span(0.0, 0.7), span(0.7, 1.5)],
        words: vec![word(0.0, 0.7), word(0.7, 1.5)],
        confidence: Some(0.92),
        tokens: None,
    }
}

fn case() -> SttCase {
    let audio = AudioInput {
        bytes: Bytes::from_static(b"RIFF"),
        format: AudioFormat::Wav,
    };
    SttCase::new("model-a", audio, "en")
}

#[test]
fn a_case_builds_the_plain_request() {
    let case = case();
    assert_eq!(case.prompt, DEFAULT_PROMPT);
    assert_eq!(
        case.request(),
        SttRequest {
            model: "model-a".into(),
            audio: case.audio.clone(),
            language: None,
            prompt: None,
            detail: SttDetail::Text,
        }
    );
}

#[test]
fn sync_passes_on_text_and_sends_the_plain_request() {
    let provider = Fixed::good();
    run(checks::stt_sync(&provider, &case()));
    assert_eq!(provider.asked(), case().request());
}

#[test]
#[should_panic(expected = "stt.sync: the transcript text is empty")]
fn sync_panics_on_empty_text() {
    let empty = Transcript {
        text: " ".into(),
        ..transcript()
    };
    run(checks::stt_sync(&Fixed::new(Ok(empty)), &case()));
}

#[test]
#[should_panic(expected = "stt.sync: the call failed with an Upstream error: no luck")]
fn sync_panics_when_the_call_fails() {
    let failure = ProviderError::new(ErrorKind::Upstream, "no luck");
    run(checks::stt_sync(&Fixed::new(Err(failure)), &case()));
}

#[test]
fn language_hint_passes_live_and_sends_the_language() {
    let provider = Fixed::good();
    run(checks::stt_language_hint(&provider, &case(), None));
    assert_eq!(provider.asked().language.as_deref(), Some("en"));
}

#[test]
#[should_panic(expected = "stt.language_hint: the request did not carry the language `en`")]
fn language_hint_panics_when_the_request_lacks_the_language() {
    run(async {
        let server = silent().await;
        checks::stt_language_hint(&Fixed::good(), &case(), Some(&server)).await;
    });
}

#[test]
#[should_panic(expected = "stt.language_hint: the transcript text is empty")]
fn language_hint_panics_on_empty_text() {
    let empty = Transcript {
        text: String::new(),
        ..transcript()
    };
    run(checks::stt_language_hint(
        &Fixed::new(Ok(empty)),
        &case(),
        None,
    ));
}

#[test]
#[should_panic(
    expected = "stt.language_hint: the case's language is empty, so there is nothing to send"
)]
fn language_hint_panics_on_a_case_without_a_language() {
    let case = SttCase {
        language: " ".into(),
        ..case()
    };
    run(checks::stt_language_hint(&Fixed::good(), &case, None));
}

#[test]
fn language_detect_passes_on_a_language_and_sends_none() {
    let provider = Fixed::good();
    run(checks::stt_language_detect(&provider, &case()));
    assert_eq!(provider.asked().language, None);
}

#[test]
#[should_panic(expected = "stt.language_detect: no language was returned")]
fn language_detect_panics_without_a_language() {
    let undetected = Transcript {
        language: None,
        ..transcript()
    };
    run(checks::stt_language_detect(
        &Fixed::new(Ok(undetected)),
        &case(),
    ));
}

#[test]
fn prompt_passes_live_and_sends_the_prompt() {
    let provider = Fixed::good();
    run(checks::stt_prompt(&provider, &case(), None));
    assert_eq!(provider.asked().prompt.as_deref(), Some(DEFAULT_PROMPT));
}

#[test]
#[should_panic(expected = "stt.prompt: the request did not carry the prompt")]
fn prompt_panics_when_the_request_lacks_the_prompt() {
    run(async {
        let server = silent().await;
        checks::stt_prompt(&Fixed::good(), &case(), Some(&server)).await;
    });
}

#[test]
#[should_panic(expected = "stt.prompt: the case's prompt is empty, so there is nothing to send")]
fn prompt_panics_on_a_case_without_a_prompt() {
    let case = SttCase {
        prompt: String::new(),
        ..case()
    };
    run(checks::stt_prompt(&Fixed::good(), &case, None));
}

#[test]
fn a_new_case_expects_the_openai_field_names() {
    let case = case();
    assert_eq!(case.language_field.as_deref(), Some("language"));
    assert_eq!(case.prompt_field.as_deref(), Some("prompt"));
}

#[test]
fn verbose_passes_on_ordered_segments_and_asks_for_segments() {
    let provider = Fixed::good();
    run(checks::stt_verbose(&provider, &case()));
    assert_eq!(provider.asked().detail, SttDetail::Segments);
}

#[test]
#[should_panic(expected = "stt.verbose: no segments were returned")]
fn verbose_panics_without_segments() {
    let bare = Transcript {
        segments: Vec::new(),
        ..transcript()
    };
    run(checks::stt_verbose(&Fixed::new(Ok(bare)), &case()));
}

#[test]
#[should_panic(expected = "stt.verbose: the segment times decrease")]
fn verbose_panics_when_a_segment_starts_before_the_one_before_it() {
    let shuffled = Transcript {
        segments: vec![span(0.7, 1.5), span(0.0, 0.7)],
        ..transcript()
    };
    run(checks::stt_verbose(&Fixed::new(Ok(shuffled)), &case()));
}

#[test]
#[should_panic(expected = "stt.verbose: the segment times decrease")]
fn verbose_panics_when_a_segment_ends_before_it_starts() {
    let backwards = Transcript {
        segments: vec![span(0.7, 0.2)],
        ..transcript()
    };
    run(checks::stt_verbose(&Fixed::new(Ok(backwards)), &case()));
}

#[test]
#[should_panic(expected = "stt.verbose: no duration was returned")]
fn verbose_panics_without_a_duration() {
    let timeless = Transcript {
        duration_seconds: None,
        ..transcript()
    };
    run(checks::stt_verbose(&Fixed::new(Ok(timeless)), &case()));
}

#[test]
fn word_timestamps_passes_on_ordered_words_and_asks_for_words() {
    let provider = Fixed::good();
    run(checks::stt_word_timestamps(&provider, &case()));
    assert_eq!(provider.asked().detail, SttDetail::Words);
}

#[test]
#[should_panic(expected = "stt.word_timestamps: no words were returned")]
fn word_timestamps_panics_without_words() {
    let bare = Transcript {
        words: Vec::new(),
        ..transcript()
    };
    run(checks::stt_word_timestamps(&Fixed::new(Ok(bare)), &case()));
}

#[test]
#[should_panic(expected = "stt.word_timestamps: the word times decrease")]
fn word_timestamps_panics_when_times_decrease() {
    let shuffled = Transcript {
        words: vec![word(0.7, 1.5), word(0.0, 0.7)],
        ..transcript()
    };
    run(checks::stt_word_timestamps(
        &Fixed::new(Ok(shuffled)),
        &case(),
    ));
}

#[test]
#[should_panic(expected = "stt.word_timestamps: the word times decrease")]
fn word_timestamps_panics_on_a_time_that_is_not_a_number() {
    let broken = Transcript {
        words: vec![word(0.0, f64::NAN)],
        ..transcript()
    };
    run(checks::stt_word_timestamps(
        &Fixed::new(Ok(broken)),
        &case(),
    ));
}

#[test]
fn confidence_passes_within_zero_to_one() {
    for confidence in [0.0, 0.92, 1.0] {
        let scored = Transcript {
            confidence: Some(confidence),
            ..transcript()
        };
        run(checks::stt_confidence(&Fixed::new(Ok(scored)), &case()));
    }
}

#[test]
#[should_panic(expected = "stt.confidence: no confidence was returned")]
fn confidence_panics_without_a_score() {
    let unscored = Transcript {
        confidence: None,
        ..transcript()
    };
    run(checks::stt_confidence(&Fixed::new(Ok(unscored)), &case()));
}

#[test]
#[should_panic(expected = "stt.confidence: the confidence 1.5 is not within 0 to 1")]
fn confidence_panics_outside_zero_to_one() {
    let overconfident = Transcript {
        confidence: Some(1.5),
        ..transcript()
    };
    run(checks::stt_confidence(
        &Fixed::new(Ok(overconfident)),
        &case(),
    ));
}
