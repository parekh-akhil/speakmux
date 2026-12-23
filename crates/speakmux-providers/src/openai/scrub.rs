//! Refuses an answer from OpenAI that is not fit to be committed as a
//! recording.
//!
//! A transcription answer of `gpt-transcribe` holds the text, the languages
//! found and the usage, and an error answer OpenAI's `error` object: neither
//! carries an id of the call in its body. The headers that hold ids
//! (`x-request-id`, `openai-organization`, `openai-project`) are never kept:
//! the conformance kit stores the content type, `retry-after` and the
//! `x-ratelimit-` headers only. So nothing is replaced here. [`fit_to_save`]
//! checks that the body is what is expected and fails closed: a body that
//! holds anything that looks like an id of the account or of a key is
//! refused, and a refused answer is not saved. A refusal says what was wrong
//! and never repeats any part of the answer.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fmt;

use speakmux_core::testkit::Recording;

use crate::recording_check::{self, NotJson, places_of};

/// What starts an id that names the account, a project, a user or a key in
/// OpenAI's answers and messages, with the refusal it brings.
const IDS: [(&[u8], Refusal); 5] = [
    (b"org-", Refusal::NamesAnOrganisation),
    (b"proj_", Refusal::NamesAProject),
    (b"user-", Refusal::NamesAUser),
    (b"sk-", Refusal::HoldsAKey),
    (b"req_", Refusal::HoldsARequestId),
];

/// Why an answer is not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Refusal {
    /// The content type says JSON and the body does not parse as JSON.
    NotJson,
    /// The body names an organisation (`org-`).
    NamesAnOrganisation,
    /// The body names a project (`proj_`).
    NamesAProject,
    /// The body names a user (`user-`).
    NamesAUser,
    /// The body holds what may be a key or a part of one (`sk-`), as an
    /// error message about a key can.
    HoldsAKey,
    /// The body holds a request id (`req_`).
    HoldsARequestId,
    /// The content type is not JSON: every answer of a transcription, and
    /// every error, is JSON.
    NotATranscriptionAnswer,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotJson => "the content type says JSON, but the body is not JSON",
            Self::NamesAnOrganisation => "the body names an organisation (`org-`)",
            Self::NamesAProject => "the body names a project (`proj_`)",
            Self::NamesAUser => "the body names a user (`user-`)",
            Self::HoldsAKey => "the body holds what may be part of a key (`sk-`)",
            Self::HoldsARequestId => "the body holds a request id (`req_`)",
            Self::NotATranscriptionAnswer => "the content type is not JSON",
        })
    }
}

impl From<NotJson> for Refusal {
    fn from(_: NotJson) -> Self {
        Self::NotJson
    }
}

/// `recording` unchanged, when it may be saved.
///
/// # Errors
///
/// Returns a [`Refusal`], and the recording must then not be saved, when the
/// content type is not JSON, the body is not JSON, or the body holds any of
/// the starts of [`IDS`] anywhere, in any field.
pub(super) fn fit_to_save(recording: Recording) -> Result<Recording, Refusal> {
    if !recording_check::says_json(&recording) {
        return Err(Refusal::NotATranscriptionAnswer);
    }
    recording_check::json_of(&recording)?;
    for (start, refusal) in IDS {
        if places_of(&recording.body, start).count() > 0 {
            return Err(refusal);
        }
    }
    Ok(recording)
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;
    use speakmux_core::testkit::Recording;

    use super::{Refusal, fit_to_save};

    fn json(body: &'static str) -> Recording {
        Recording {
            name: "stt_sync".to_owned(),
            status: 200,
            headers: vec![("content-type".to_owned(), "application/json".to_owned())],
            body: Bytes::from_static(body.as_bytes()),
            note: None,
        }
    }

    #[test]
    fn a_transcription_answer_is_saved_as_it_is() {
        let answer = json(
            r#"{"text":"What is the weather?","languages":[{"code":"en"}],"usage":{"type":"duration","seconds":3}}"#,
        );

        assert_eq!(fit_to_save(answer.clone()), Ok(answer));
    }

    #[test]
    fn an_error_answer_is_saved_as_it_is() {
        let answer = json(
            r#"{"error":{"message":"The model `x` does not exist.","type":"invalid_request_error","param":null,"code":"model_not_found"}}"#,
        );

        assert_eq!(fit_to_save(answer.clone()), Ok(answer));
    }

    #[test]
    fn an_answer_that_names_the_account_or_a_key_is_refused() {
        let cases = [
            (
                r#"{"error":{"message":"in organization org-abc"}}"#,
                Refusal::NamesAnOrganisation,
            ),
            (
                r#"{"error":{"message":"project proj_abc"}}"#,
                Refusal::NamesAProject,
            ),
            (r#"{"error":{"message":"user-abc"}}"#, Refusal::NamesAUser),
            (
                r#"{"error":{"message":"Incorrect API key provided: sk-proj-****abcd."}}"#,
                Refusal::HoldsAKey,
            ),
            (r#"{"text":"hi","id":"req_123"}"#, Refusal::HoldsARequestId),
        ];
        for (body, refusal) in cases {
            assert_eq!(fit_to_save(json(body)), Err(refusal), "{body}");
        }
    }

    #[test]
    fn an_answer_that_is_not_json_is_refused() {
        let mut not_json = json("{");
        assert_eq!(fit_to_save(not_json.clone()), Err(Refusal::NotJson));
        not_json.headers = vec![("content-type".to_owned(), "text/plain".to_owned())];
        assert_eq!(fit_to_save(not_json), Err(Refusal::NotATranscriptionAnswer));
    }

    #[test]
    fn a_refusal_repeats_no_part_of_the_answer() {
        let refused = fit_to_save(json(r#"{"error":{"message":"org-secret"}}"#)).unwrap_err();

        assert!(!refused.to_string().contains("secret"));
    }
}
