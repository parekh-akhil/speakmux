//! The request line of the log for a request with a language: the language
//! and the chain that ran, and nothing secret a client put in `language`,
//! `voice` or `input`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_capture;
mod server_common;
mod server_heard;
mod server_replay;
mod server_speech;

use serde_json::json;
use server_capture::capture;
use server_common::Running;
use server_heard::{ENGLISH, GUJARATI, Heard, chain, start};
use server_replay::{form, post};
use server_speech::say;

/// A chain name the configuration takes and no line may show: it is longer
/// than a name that is shown.
const LONG: &str = "zq-a-chain-name-of-more-than-32-characters";

/// Chains of both kinds whose `languages` name another, and a chain whose
/// `languages` name one that may not be shown.
fn chains() -> String {
    [
        chain("speak", "tts", &["a/m"], "default_language = \"en\""),
        "[chains.speak.languages]\ngu = \"speak-gu\"\n\n".to_owned(),
        chain("speak-gu", "tts", &["a/m"], ""),
        chain("plain", "tts", &["a/m"], ""),
        format!("[chains.plain.languages]\ngu = \"{LONG}\"\n\n"),
        chain(LONG, "tts", &["a/m"], ""),
        chain("listen", "stt", &["a/m"], ""),
        "[chains.listen.languages]\nar = \"listen-ar\"\n\n".to_owned(),
        chain("listen-ar", "stt", &["a/m"], ""),
    ]
    .concat()
}

/// The fields of each request line from `model` on.
fn routed(lines: &[String]) -> Vec<&str> {
    lines
        .iter()
        .filter(|line| line.contains("speakmux::request:"))
        .map(|line| &line[line.find("model=").unwrap()..])
        .collect()
}

#[tokio::test]
async fn the_line_has_the_language_and_the_chain_that_ran_when_it_is_another() {
    let a = Heard::default();
    let gateway = start(&[("a", &a)], &chains()).await;
    let (captured, _guard) = capture();

    for (model, text, language) in [
        ("speak", ENGLISH, None),
        ("speak", GUJARATI, None),
        ("speak", ENGLISH, Some("GU-in")),
        ("plain", ENGLISH, None),
        ("plain", GUJARATI, None),
        ("a/m", GUJARATI, None),
    ] {
        let body = json!({ "model": model, "input": text, "voice": "v", "language": language });
        assert_eq!(say(&gateway, &body).await.status().as_u16(), 200);
    }
    post(&gateway, form(&[("model", "listen"), ("language", "ar")])).await;
    post(&gateway, form(&[("model", "listen")])).await;
    gateway.stop().await.unwrap();

    assert_eq!(
        routed(&captured.lines()),
        [
            "model=\"speak\" language=\"en\" attempts=1",
            "model=\"speak\" language=\"gu\" chain=\"speak-gu\" attempts=1",
            "model=\"speak\" language=\"GU-in\" chain=\"speak-gu\" attempts=1",
            "model=\"plain\" attempts=1",
            "model=\"plain\" language=\"gu\" chain=\"(model not shown)\" attempts=1",
            "model=\"a/m\" language=\"gu\" attempts=1",
            "model=\"listen\" language=\"ar\" chain=\"listen-ar\" attempts=1",
            "model=\"listen\" attempts=1",
        ]
    );
}

/// The answers to three speech requests with `language`, one answered, one
/// refused by its target and one without a voice, and to a transcription
/// with it.
async fn asked_in(gateway: &Running, language: &str) -> Vec<reqwest::Response> {
    let mut answers = Vec::new();
    for (model, voice) in [
        ("a/m", Some("zq-voice-marker")),
        ("english", Some("zq-voice-marker")),
        ("a/m", None),
    ] {
        let body = json!({ "model": model, "input": "zq-text-marker", "voice": voice,
                           "language": language });
        answers.push(say(gateway, &body).await);
    }
    answers.push(
        post(
            gateway,
            form(&[("model", "listen"), ("language", language)]),
        )
        .await,
    );
    answers
}

/// A language that has not the form of a code is written as a stand-in, for
/// a request that was answered, refused by the target and refused for its
/// missing voice alike. No line and no answer has the voice or the text.
#[tokio::test]
async fn a_language_that_may_be_a_secret_is_not_written() {
    let a = Heard::default();
    let english = Heard::speaks(&["en"]);
    let refusing = chain("english", "tts", &["b/m"], "");
    let text = chains() + &refusing;
    let gateway = start(&[("a", &a), ("b", &english)], &text).await;
    let (captured, _guard) = capture();
    let odd = [
        "sk_live_marker",
        "ar\r\nmarker=\"x\"",
        "\u{0}\u{1b}marker",
        "मराठी-marker",
    ];
    let mut answers = Vec::new();

    for language in odd {
        answers.extend(asked_in(&gateway, language).await);
    }
    gateway.stop().await.unwrap();

    let lines = captured.lines();
    let requests = routed(&lines);
    assert_eq!(requests.len(), 4 * odd.len(), "{lines:#?}");
    for line in requests {
        assert!(
            line.contains(" language=\"(language not shown)\" "),
            "{line}"
        );
    }
    assert!(
        lines.iter().all(|line| !line.contains("marker")),
        "{lines:#?}"
    );
    for answer in answers {
        let head = format!("{:?}", answer.headers());
        let text = format!("{head}{}", answer.text().await.unwrap());
        assert!(!text.contains("marker"), "{text}");
    }
}
