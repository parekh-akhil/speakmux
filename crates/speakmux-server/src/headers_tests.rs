//! The value of `X-Speakmux-Attempts`: runs collapsed, no key number, and
//! a length cap with the count of what was left out.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use axum::response::IntoResponse;
use speakmux_core::speech::{ErrorKind, ProviderError};

use super::*;

fn attempt(provider: &str, credential: usize, model: &str, outcome: &'static str) -> Attempt {
    let target = TargetId {
        provider: provider.to_owned(),
        credential,
        model: model.to_owned(),
    };
    let latency = Duration::from_millis(1234);
    let kind = match outcome {
        "ok" => return Attempt::answered(target, latency),
        "provider_auth" => ErrorKind::Auth,
        "provider_quota" => ErrorKind::Quota,
        "provider_error" => ErrorKind::Upstream,
        other => panic!("no kind for {other}"),
    };
    Attempt::failed(
        target,
        ProviderError::new(kind, "zq-provider-text"),
        latency,
    )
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

/// A model of `parts` parts of 32 characters, each of two short words, so it
/// is shown.
fn long_model(parts: usize) -> String {
    vec!["abcdefghijklmnop-rstuvwxyz012345"; parts].join("/")
}

#[test]
fn a_long_value_is_cut_with_the_count_of_the_attempts_left_out() {
    let model = long_model(3);
    let attempts: Vec<Attempt> = (0..40)
        .map(|place| {
            let provider = if place % 2 == 0 { "a" } else { "b" };
            attempt(provider, 0, &model, "provider_error")
        })
        .collect();

    let value = attempts_value(&attempts);

    let (shown, more) = value.rsplit_once(", +").unwrap();
    let written = shown.split(", ").count();
    assert_eq!(more, format!("{} more", 40 - written));
    assert!(shown.split(", ").all(|entry| entry.contains(&model)));
    assert!(HeaderValue::from_str(&value).is_ok());
}

/// Whatever the number of attempts and the length of their names, the
/// value with its count of what was left out holds at most
/// `MAX_ATTEMPTS_LENGTH` bytes.
#[test]
fn the_value_with_its_count_never_passes_the_cap() {
    for parts in 1..=6 {
        let model = long_model(parts);
        for count in [1, 5, 9, 10, 11, 12, 13, 50, 99, 100, 101, 999, 1000, 1001] {
            let attempts: Vec<Attempt> = (0..count)
                .map(|place| attempt(&format!("p{}", place % 7), 0, &model, "provider_error"))
                .collect();

            let value = attempts_value(&attempts);

            assert!(
                value.len() <= MAX_ATTEMPTS_LENGTH,
                "{parts} {count}: {}",
                value.len()
            );
            let fits = attempts.len() * (model.len() + 20) < MAX_ATTEMPTS_LENGTH / 2;
            assert!(!fits || !value.contains(" more"), "{value}");
        }
    }
}

/// A model that may not be shown, because it could be a key written in the
/// wrong place, is named by a fixed placeholder in every header.
#[test]
fn a_model_that_may_not_be_shown_is_replaced_in_every_header() {
    for secret in [
        "sk-proj-ZQSECRETabcdef0123456789",
        "sk-ZQ_SECRET.0123456789",
    ] {
        is_replaced_in_every_header(secret);
    }
}

fn is_replaced_in_every_header(secret: &str) {
    let attempts = vec![
        attempt("a", 0, secret, "provider_auth"),
        attempt("b", 0, secret, "ok"),
    ];
    let routed = Routed {
        value: (),
        target: attempts[1].target.clone(),
        attempts,
        latency: Duration::from_millis(5),
    };

    let response = answered("done".into_response(), &routed);

    let header = |name: HeaderName| response.headers()[name].to_str().unwrap().to_owned();
    assert_eq!(
        header(ATTEMPTS),
        format!("a/{HIDDEN_MODEL} provider_auth, b/{HIDDEN_MODEL} ok")
    );
    assert_eq!(header(MODEL), HIDDEN_MODEL);
    assert!(HeaderValue::from_str(HIDDEN_MODEL).is_ok());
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
