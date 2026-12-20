//! What [`fit_to_save`] cleans, keeps and refuses.

use bytes::Bytes;
use speakmux_core::testkit::Recording;

use super::{Refusal, fit_to_save};
use crate::recording_check::wav::tests::{STREAMED, wav};

/// A request id, a clip hash and an utterance id as Deepgram writes them.
const REQUEST_ID: &str = "6f2b8d0e-1a2b-4c3d-8e9f-0a1b2c3d4e5f";
const SHA256: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const UTTERANCE_ID: &str = "0b9e9f3c-77aa-4d55-9a1e-3c2b1a0f9e8d";

/// The UUID of a model, which is kept.
const MODEL_ID: &str = "1abfe86b-e047-4eed-858a-35e5625b41ee";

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

/// A transcription answer in Deepgram's shape, with `transaction_key`.
fn transcription(transaction_key: &str) -> String {
    format!(
        "{{\"metadata\":{{\"transaction_key\":\"{transaction_key}\",\"request_id\":\
         \"{REQUEST_ID}\",\"sha256\":\"{SHA256}\",\"duration\":2.5,\"models\":[\"{MODEL_ID}\"],\
         \"model_info\":{{\"{MODEL_ID}\":{{\"name\":\"general-nova-3\"}}}}}},\"results\":{{\
         \"channels\":[{{\"alternatives\":[{{\"transcript\":\"Hello.\"}}]}}],\"utterances\":\
         [{{\"start\":0.1,\"end\":0.9,\"transcript\":\"Hello.\",\"id\":\"{UTTERANCE_ID}\"}}]}}}}"
    )
}

fn zeros(length: usize) -> String {
    "0".repeat(length)
}

#[test]
fn the_ids_of_the_call_are_replaced_with_zeros_and_the_note_names_them() {
    let fit = fit_to_save(json_answer(&transcription("deprecated"))).unwrap();

    let expected = transcription("deprecated")
        .replace(REQUEST_ID, &zeros(36))
        .replace(SHA256, &zeros(64))
        .replace(UTTERANCE_ID, &zeros(36));
    assert_eq!(String::from_utf8_lossy(&fit.body), expected);
    assert_eq!(
        fit.note.as_deref(),
        Some(
            "Edited after capture: `metadata.request_id`, `metadata.sha256`, \
             `results.utterances[].id` replaced with zeros, because they belong to the call \
             that was made. Nothing else was changed."
        )
    );
    assert!(String::from_utf8_lossy(&fit.body).contains(MODEL_ID));
}

#[test]
fn a_transaction_key_that_holds_something_is_replaced_too() {
    let fit = fit_to_save(json_answer(&transcription("tk-1234"))).unwrap();

    assert!(String::from_utf8_lossy(&fit.body).contains("\"transaction_key\":\"0000000\""));
    assert!(fit.note.unwrap().contains("`metadata.transaction_key`"));
}

#[test]
fn a_recording_already_cleaned_is_kept_as_it_is() {
    let fit = fit_to_save(json_answer(&transcription("deprecated"))).unwrap();

    assert_eq!(fit_to_save(fit.clone()), Ok(fit));
}

#[test]
fn the_request_id_of_an_error_is_replaced() {
    let body = format!(
        "{{\"err_code\":\"INVALID_AUTH\",\"err_msg\":\"Invalid credentials.\",\"request_id\":\
         \"{REQUEST_ID}\"}}"
    );
    let captured = Recording {
        status: 401,
        ..json_answer(&body)
    };

    let fit = fit_to_save(captured).unwrap();

    assert_eq!(
        String::from_utf8_lossy(&fit.body),
        body.replace(REQUEST_ID, &zeros(36))
    );
    assert_eq!(fit.status, 401);
    assert!(fit.note.unwrap().contains("`request_id`"));
}

#[test]
fn an_answer_without_ids_is_kept_as_it_is() {
    let plain =
        json_answer(r#"{"err_code":"Too Many Requests","err_msg":"Please try again later."}"#);

    assert_eq!(fit_to_save(plain.clone()), Ok(plain));
}

#[test]
fn an_id_that_is_not_a_string_is_refused() {
    let refusal = fit_to_save(json_answer(r#"{"metadata":{"request_id":7}}"#)).unwrap_err();

    assert_eq!(refusal, Refusal::NotAString("metadata.request_id"));
    assert_eq!(refusal.to_string(), "`metadata.request_id` is not a string");
}

#[test]
fn an_id_written_twice_is_refused() {
    let body = format!("{{\"request_id\":\"{REQUEST_ID}\",\"err_msg\":\"{REQUEST_ID}\"}}");

    let refusal = fit_to_save(json_answer(&body)).unwrap_err();

    assert_eq!(refusal, Refusal::NotFoundOnce("request_id", 2));
}

#[test]
fn a_uuid_that_is_not_a_models_is_refused() {
    let body = format!("{{\"err_msg\":\"Project {UTTERANCE_ID} has no access to this model.\"}}");
    let in_text = answer("text/plain", body.as_bytes());

    assert_eq!(fit_to_save(json_answer(&body)), Err(Refusal::IdRemains));
    assert_eq!(fit_to_save(in_text), Err(Refusal::IdRemains));
}

#[test]
fn a_body_that_says_json_and_is_not_is_refused() {
    assert_eq!(fit_to_save(json_answer("{not json")), Err(Refusal::NotJson));
}

#[test]
fn a_wav_answer_is_kept_as_it_is_and_only_its_notes_are_searched() {
    let id = REQUEST_ID.as_bytes();
    let samples = [id, id].concat();
    let clean = answer(
        "audio/wav",
        &wav(&[(b"fmt ", &[0; 16]), (b"data", &samples)], STREAMED),
    );
    let noted = answer(
        "audio/wav",
        &wav(
            &[(b"fmt ", &[0; 16]), (b"LIST", id), (b"data", &[0, 0])],
            STREAMED,
        ),
    );

    assert_eq!(fit_to_save(clean.clone()), Ok(clean));
    assert_eq!(fit_to_save(noted), Err(Refusal::IdRemains));
}

#[test]
fn a_body_that_says_wav_and_is_not_whole_is_refused() {
    assert_eq!(
        fit_to_save(answer("audio/wav", b"RIFF")),
        Err(Refusal::NotWav)
    );
}

#[test]
fn other_audio_is_kept_as_it_is_unless_it_holds_a_uuid() {
    let mp3 = answer("audio/mpeg", b"ID3\x04\x00\xff\xfb\x90\x00");
    let tagged = answer("audio/mpeg", format!("ID3 {REQUEST_ID}").as_bytes());

    assert_eq!(fit_to_save(mp3.clone()), Ok(mp3));
    assert_eq!(fit_to_save(tagged), Err(Refusal::IdRemains));
}
