//! The value of `X-Speakmux-Attempts`: runs collapsed, no key number, and
//! a length cap with the count of what was left out.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use axum::response::IntoResponse;

use super::*;

fn attempt(provider: &str, credential: usize, model: &str, outcome: &'static str) -> Attempt {
    Attempt {
        target: TargetId {
            provider: provider.to_owned(),
            credential,
            model: model.to_owned(),
        },
        outcome: if outcome == "ok" {
            Ok(())
        } else {
            Err(outcome)
        },
        latency: Duration::from_millis(1234),
    }
}

#[test]
fn runs_of_equal_attempts_are_written_once_with_their_count() {
    let attempts = [
        attempt("a", 0, "m", "provider_quota"),
        attempt("a", 0, "m", "provider_quota"),
        attempt("a", 1, "m", "provider_quota"),
        attempt("b", 0, "m", "provider_error"),
        attempt("a", 0, "m", "provider_quota"),
        attempt("groq", 0, "whisper-large-v3", "ok"),
    ];

    assert_eq!(
        attempts_value(&attempts),
        "a/m provider_quota x3, b/m provider_error, a/m provider_quota, \
         groq/whisper-large-v3 ok"
    );
}

#[test]
fn no_attempt_gives_an_empty_value() {
    assert_eq!(attempts_value(&[]), "");
}

#[test]
fn a_long_value_is_cut_with_the_count_of_the_attempts_left_out() {
    let model = "m".repeat(90);
    let attempts: Vec<Attempt> = (0..40)
        .map(|place| {
            let provider = if place % 2 == 0 { "a" } else { "b" };
            attempt(provider, 0, &model, "provider_error")
        })
        .collect();

    let value = attempts_value(&attempts);

    let (shown, more) = value.rsplit_once(", +").unwrap();
    assert!(shown.len() <= MAX_ATTEMPTS_LENGTH, "{}", shown.len());
    let written = shown.split(", ").count();
    assert_eq!(more, format!("{} more", 40 - written));
    assert!(HeaderValue::from_str(&value).is_ok());
}

#[test]
fn the_answering_target_is_named_without_its_key_number() {
    let attempts = vec![
        attempt("a", 0, "m", "provider_auth"),
        attempt("groq", 1, "whisper-large-v3", "ok"),
        attempt("groq", 1, "whisper-large-v3", "ok"),
    ];
    let routed = Routed {
        value: (),
        target: attempts[2].target.clone(),
        attempts,
        latency: Duration::from_millis(2468),
    };

    let response = answered("done".into_response(), &routed);

    let header = |name: HeaderName| response.headers()[name].to_str().unwrap().to_owned();
    assert_eq!(
        header(ATTEMPTS),
        "a/m provider_auth, groq/whisper-large-v3 ok x2"
    );
    assert_eq!(header(PROVIDER), "groq");
    assert_eq!(header(MODEL), "whisper-large-v3");
    assert_eq!(header(LATENCY_MS), "2468");
}

#[test]
fn a_request_without_an_answer_names_no_provider() {
    let attempts = [attempt("a", 0, "m", "provider_auth")];

    let response = tried("failed".into_response(), &attempts);

    assert_eq!(response.headers()[ATTEMPTS], "a/m provider_auth");
    for name in [PROVIDER, MODEL, LATENCY_MS] {
        assert!(response.headers().get(name).is_none());
    }
}
