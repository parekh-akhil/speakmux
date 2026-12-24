//! What [`fit_to_save`] cleans, keeps and refuses.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use speakmux_core::testkit::Recording;

use super::{Refusal, fit_to_save};
use crate::recording_check::wav::tests::wav;

/// The id of an interaction and of its steps, as the tests write them.
const INTERACTION_ID: &str = "interactions/Xy7kQ2mN9pL4";
const INPUT_STEP_ID: &str = "step_a1B2c3";
const OUTPUT_STEP_ID: &str = "Zr8w5Tq";

/// The format chunk of a WAV file.
const FORMAT: (&[u8; 4], &[u8]) = (b"fmt ", &[1, 0, 1, 0, 0xc0, 0x5d, 0, 0]);

fn answer(content_type: &str, body: &[u8]) -> Recording {
    Recording {
        name: "answer".to_owned(),
        status: 200,
        headers: vec![("content-type".to_owned(), content_type.to_owned())],
        body: Bytes::copy_from_slice(body),
        note: None,
    }
}

fn json_answer(body: &str) -> Recording {
    answer("application/json", body.as_bytes())
}

/// An interaction in Google's shape whose model output is `output`.
fn interaction(output: &str) -> String {
    format!(
        "{{\"id\":\"{INTERACTION_ID}\",\"status\":\"completed\",\"steps\":[{{\"id\":\
         \"{INPUT_STEP_ID}\",\"type\":\"user_input\",\"content\":[{{\"type\":\"text\",\"text\":\
         \"x\"}}]}},{{\"id\":\"{OUTPUT_STEP_ID}\",\"type\":\"model_output\",\"content\":\
         [{output}]}}]}}"
    )
}

/// A text part that says `text`.
fn text(text: &str) -> String {
    format!("{{\"type\":\"text\",\"text\":\"{text}\"}}")
}

/// An audio part whose data is `audio` in base64.
fn audio(audio: &[u8]) -> String {
    format!(
        "{{\"type\":\"audio\",\"data\":\"{}\",\"mime_type\":\"audio/wav\"}}",
        STANDARD.encode(audio)
    )
}

/// `id` with what follows `kept` replaced by zeros.
fn zeroed(id: &str, kept: &str) -> String {
    format!("{kept}{}", "0".repeat(id.len() - kept.len()))
}

/// [`interaction`] of `output` as it is once cleaned.
fn cleaned(output: &str) -> String {
    interaction(output)
        .replace(INTERACTION_ID, &zeroed(INTERACTION_ID, "interactions/"))
        .replace(INPUT_STEP_ID, &zeroed(INPUT_STEP_ID, "step_"))
        .replace(OUTPUT_STEP_ID, &zeroed(OUTPUT_STEP_ID, ""))
}

#[test]
fn the_ids_of_the_call_are_replaced_after_their_start_and_the_note_names_them() {
    let fit = fit_to_save(json_answer(&interaction(&text("Hello world")))).unwrap();

    assert_eq!(
        String::from_utf8_lossy(&fit.body),
        cleaned(&text("Hello world"))
    );
    assert_eq!(
        fit.note.as_deref(),
        Some(
            "Edited after capture: `id`, `steps[].id` replaced with zeros after their start, \
             because they belong to the call that was made. Nothing else was changed."
        )
    );
}

#[test]
fn a_recording_already_cleaned_is_kept_as_it_is() {
    let fit = fit_to_save(json_answer(&interaction(&text("Hello")))).unwrap();

    assert_eq!(fit_to_save(fit.clone()), Ok(fit));
}

#[test]
fn an_error_answer_without_ids_is_kept_as_it_is() {
    let invalid_key = json_answer(
        r#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT","details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"API_KEY_INVALID","domain":"googleapis.com","metadata":{"service":"generativelanguage.googleapis.com"}}]}}"#,
    );

    assert_eq!(fit_to_save(invalid_key.clone()), Ok(invalid_key));
}

/// Google sent its answer to a wrong key inside a JSON array of one element.
#[test]
fn an_error_answer_inside_an_array_is_kept_as_it_is() {
    let invalid_key = json_answer(
        r#"[{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT","details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"API_KEY_INVALID","domain":"googleapis.com","metadata":{"service":"generativelanguage.googleapis.com"}}]}}]"#,
    );

    assert_eq!(fit_to_save(invalid_key.clone()), Ok(invalid_key));
}

#[test]
fn an_id_that_is_not_a_string_is_refused() {
    let refusal = fit_to_save(json_answer(r#"{"id":7,"status":"completed"}"#)).unwrap_err();

    assert_eq!(refusal, Refusal::NotAString("id"));
    assert_eq!(refusal.to_string(), "`id` is not a string");
}

#[test]
fn an_id_written_twice_is_refused() {
    let body = interaction(&text(INPUT_STEP_ID));

    let refusal = fit_to_save(json_answer(&body)).unwrap_err();

    assert_eq!(refusal, Refusal::NotFoundOnce("steps[].id", 2));
}

#[test]
fn another_interaction_id_a_project_number_or_a_key_is_refused() {
    let cases = [
        (text("see interactions/Ab12"), Refusal::IdRemains),
        (text("see interactions/"), Refusal::IdRemains),
        (
            text("projects/123456 has no access"),
            Refusal::NamesAProject,
        ),
        (text("an AIzaSy key"), Refusal::HoldsAKey),
    ];
    for (output, refusal) in cases {
        assert_eq!(
            fit_to_save(json_answer(&interaction(&output))),
            Err(refusal),
            "{output}"
        );
    }
    let in_text = answer("text/plain", b"key AIzaSy");
    assert_eq!(fit_to_save(in_text), Err(Refusal::HoldsAKey));
}

#[test]
fn a_project_named_by_its_name_is_kept() {
    let output = text("projects/my-project is fine");

    let fit = fit_to_save(json_answer(&interaction(&output))).unwrap();

    assert_eq!(String::from_utf8_lossy(&fit.body), cleaned(&output));
}

#[test]
fn the_base64_of_audio_is_not_searched_and_is_kept_as_it_is() {
    // `AIza` and `interactions/` occur in this base64 by chance.
    let samples = STANDARD.decode("AIzaAAAAinteractions/AAA").unwrap();
    let pcm = audio(&samples);
    let speech = audio(&wav(&[FORMAT, (b"data", &samples)], None));

    for output in [pcm, speech] {
        let fit = fit_to_save(json_answer(&interaction(&output))).unwrap();

        assert_eq!(String::from_utf8_lossy(&fit.body), cleaned(&output));
    }
}

#[test]
fn the_notes_of_a_wav_file_in_the_answer_are_searched() {
    let noted = wav(&[FORMAT, (b"LIST", b"AIzaSy"), (b"data", &[0, 0])], None);
    let not_whole = [b"RIFF".as_slice(), &[4, 0, 0, 0], b"WAVE"].concat();

    let refused = |audio_part: String| fit_to_save(json_answer(&interaction(&audio_part)));

    assert_eq!(refused(audio(&noted)), Err(Refusal::HoldsAKey));
    assert_eq!(refused(audio(&not_whole)), Err(Refusal::NotWav));
}

#[test]
fn audio_that_is_not_base64_or_not_a_string_is_refused() {
    let not_base64 = r#"{"type":"audio","data":"UklGR*not base64*"}"#;
    let not_a_string = r#"{"type":"audio","data":7}"#;

    let refused = |audio_part: &str| fit_to_save(json_answer(&interaction(audio_part)));

    assert_eq!(refused(not_base64), Err(Refusal::NotBase64));
    assert_eq!(
        refused(not_a_string),
        Err(Refusal::NotAString("steps[].content[].data"))
    );
}

#[test]
fn a_body_that_says_json_and_is_not_is_refused() {
    assert_eq!(fit_to_save(json_answer("{not json")), Err(Refusal::NotJson));
}

#[test]
fn a_body_that_says_wav_and_is_not_whole_is_refused() {
    assert_eq!(
        fit_to_save(answer("audio/wav", b"RIFF")),
        Err(Refusal::NotWav)
    );
}

#[test]
fn the_ids_of_a_streamed_answer_are_replaced_and_its_audio_is_not_searched() {
    let stream = |last: &str| {
        let body = format!(
            "event: interaction.created\ndata: {{\"interaction\":{{\"id\":\"v1_abc\"}},\"event_id\":\"e1\"}}\n\n\
             event: step.delta\ndata: {{\"delta\":{{\"type\":\"audio\",\"data\":\"AIzaAAAA\"}},\"event_id\":\"e2\"}}\n\n\
             event: step.delta\ndata: {{\"delta\":{{\"type\":\"audio\",\"data\":\"AIzaAAAA\"}}}}\n\n\
             event: error\ndata: {{\"error\":{{\"message\":\"{last}\"}}}}\n\n\
             event: done\ndata: [DONE]\n\n"
        );
        fit_to_save(answer("text/event-stream", body.as_bytes()))
    };

    let fit = stream("fine").unwrap();
    let body = String::from_utf8_lossy(&fit.body).into_owned();
    assert!(!body.contains("v1_abc") && !body.contains("e1") && !body.contains("e2"));
    assert_eq!(body.matches("AIzaAAAA").count(), 2);
    assert!(fit.note.as_ref().unwrap().contains("`event_id`"));
    assert_eq!(fit_to_save(fit.clone()), Ok(fit));

    assert_eq!(stream("projects/123"), Err(Refusal::NamesAProject));
    assert_eq!(stream("AIzaSy"), Err(Refusal::HoldsAKey));
    assert_eq!(stream("interactions/abc"), Err(Refusal::IdRemains));
}
