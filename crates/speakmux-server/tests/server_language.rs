//! The language of a request through the running server: the chain it
//! chooses, what the provider is sent, `X-Speakmux-Language` and
//! `X-Speakmux-Ignored`, and the answer when no target speaks it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod server_common;
mod server_heard;
mod server_replay;
mod server_speech;

use serde_json::{Value, json};
use server_common::{Running, error_answer};
use server_heard::{ENGLISH, GUJARATI, HINDI, Heard, chain, start};
use server_replay::{form, header, post};
use server_speech::say;

/// What a client can put in `language` that is no code: a secret, text that
/// would end a header, control characters and letters that are not ASCII.
const ODD: [&str; 7] = [
    "sk_live_marker",
    "ar\r\nx-evil: marker",
    "ar\u{0}marker",
    "\u{7f}marker\u{1b}[31m",
    "हिन्दी-marker",
    " ",
    "marker-0123456789",
];

/// The entries `first` and `second`, with a chain of each kind on `first`
/// that names another on `second` for `ar` and `gu`. The speech chains have
/// a default voice, and `speak` has `extra`.
async fn gateway(first: &Heard, second: &Heard, extra: &str) -> Running {
    let voice = "default_voice = \"anna\"\n";
    let text = [
        chain("speak", "tts", &["a/m"], &format!("{voice}{extra}")),
        "[chains.speak.languages]\nar = \"speak-2\"\ngu = \"speak-2\"\n\n".to_owned(),
        chain("speak-2", "tts", &["b/m"], ""),
        chain("listen", "stt", &["a/m"], ""),
        "[chains.listen.languages]\nar = \"listen-2\"\n\n".to_owned(),
        chain("listen-2", "stt", &["b/m"], ""),
    ];
    start(&[("a", first), ("b", second)], &text.concat()).await
}

/// A speech request to `model` in `language`, when there is one.
async fn speak(
    gateway: &Running,
    model: &str,
    text: &str,
    language: Option<&str>,
) -> reqwest::Response {
    let body = json!({ "model": model, "input": text, "voice": "anna", "language": language });
    say(gateway, &body).await
}

/// A speech request of `text` to `speak` with no language.
async fn speak_to(gateway: &Running, text: &str) -> reqwest::Response {
    speak(gateway, "speak", text, None).await
}

/// The languages the speech requests of `heard` had.
fn languages(heard: &Heard) -> Vec<Option<String>> {
    let spoken = heard.spoken();
    spoken.into_iter().map(|(_, language)| language).collect()
}

/// The language sent, found or the default chooses the chain, reaches the
/// provider, and is in the answer as written. Only a sent one is named as
/// ignored, though the provider has no place for any.
#[tokio::test]
async fn the_language_chooses_the_chain_and_is_in_the_answer() {
    let cases = [
        // Text, sent, the attempts, the language, and whether it is ignored.
        (ENGLISH, Some("AR-eg"), "b/m ok", "AR-eg", true),
        (HINDI, Some("en"), "a/m ok", "en", true),
        (GUJARATI, None, "b/m ok", "gu", false),
        (GUJARATI, Some(""), "b/m ok", "gu", false),
        (HINDI, None, "a/m ok", "hi", false),
        (ENGLISH, None, "b/m ok", "ar-SA", false),
    ];
    for (text, sent, attempts, language, ignored) in cases {
        let (a, b) = (Heard::default(), Heard::default());
        let gateway = gateway(&a, &b, "default_language = \"ar-SA\"").await;

        let response = speak(&gateway, "speak", text, sent).await;

        let case = format!("{text} {sent:?}");
        let got = |name: &str| header(&response, name);
        assert_eq!(response.status().as_u16(), 200, "{case}");
        assert_eq!(got("x-speakmux-attempts").unwrap(), attempts, "{case}");
        assert_eq!(got("x-speakmux-language").unwrap(), language, "{case}");
        let named = ignored.then(|| "language".to_owned());
        assert_eq!(got("x-speakmux-ignored"), named, "{case}");
        let heard = [languages(&a), languages(&b)].concat();
        assert_eq!(heard, [Some(language.to_owned())], "{case}");
        gateway.stop().await.unwrap();
    }
}

/// A model named directly has the language sent or found, and no chain is
/// chosen for it. A text without a known language has no header.
#[tokio::test]
async fn a_model_named_directly_has_no_chain_and_no_default_language() {
    let (a, b) = (Heard::default(), Heard::default());
    let gateway = gateway(&a, &b, "default_language = \"en\"").await;

    for (text, sent, language) in [
        (ENGLISH, None, None),
        (GUJARATI, None, Some("gu")),
        (ENGLISH, Some("ar"), Some("ar")),
    ] {
        let response = speak(&gateway, "a/m", text, sent).await;
        assert_eq!(response.status().as_u16(), 200);
        let shown = header(&response, "x-speakmux-language");
        assert_eq!(shown.as_deref(), language);
    }
    assert!(b.spoken().is_empty());
    gateway.stop().await.unwrap();
}

/// No target speaks the language: the answer names `language`, says where
/// the language came from when the client did not send it, and repeats
/// neither the code nor the text. The header has the code.
#[tokio::test]
async fn an_unsupported_language_is_an_error_that_says_where_it_came_from() {
    let english = Heard::speaks(&["en"]);
    let gateway = gateway(&english, &english, "default_language = \"fr\"").await;
    let cases = [
        (
            HINDI,
            Some("xq"),
            "xq",
            ["the language of the request", "not one of"],
        ),
        (
            HINDI,
            None,
            "hi",
            ["found from the script of `input`", "send `language`"],
        ),
        (
            ENGLISH,
            None,
            "fr",
            ["`default_language`", "send `language`"],
        ),
    ];

    for (text, sent, language, said) in cases {
        let response = speak(&gateway, "speak", text, sent).await;
        assert_eq!(
            header(&response, "x-speakmux-attempts").unwrap(),
            "a/m unsupported_language"
        );
        let shown = header(&response, "x-speakmux-language");
        assert_eq!(shown.as_deref(), Some(language));
        let body = error_answer(response, 400, "unsupported_language").await;
        assert_eq!(body["error"]["param"], "language");
        let message = body["error"]["message"].as_str().unwrap();
        for part in said {
            assert!(message.contains(part), "{part} in {message}");
        }
        for private in [text, &format!("`{language}`"), &format!("\"{language}\"")] {
            assert!(!message.contains(private), "{private} in {message}");
        }
    }
    assert!(english.spoken().is_empty());
    gateway.stop().await.unwrap();
}

/// A target that refuses the language is not called, and the chain moves
/// on: when the next target's call fails, the answer is that failure, with
/// both attempts and the language in the headers.
#[tokio::test]
async fn a_refused_language_before_a_failed_call() {
    let (english, spent) = (Heard::speaks(&["en"]), Heard::out_of_quota());
    let speak = chain("speak", "tts", &["a/m", "b/m"], "default_voice = \"anna\"");
    let gateway = start(&[("a", &english), ("b", &spent)], &speak).await;

    let response = speak_to(&gateway, HINDI).await;

    assert_eq!(
        header(&response, "x-speakmux-attempts").unwrap(),
        "a/m unsupported_language, b/m provider_quota"
    );
    assert_eq!(header(&response, "x-speakmux-language").unwrap(), "hi");
    let body = error_answer(response, 429, "provider_quota").await;
    assert_eq!(body["error"]["param"], Value::Null);
    assert!(english.spoken().is_empty());
    assert_eq!(languages(&spent), [Some("hi".to_owned())]);
    gateway.stop().await.unwrap();
}

/// The header is on every answer of a request whose chain was chosen, such
/// as the one for a missing voice, and on no answer before that.
#[tokio::test]
async fn an_error_after_the_chain_is_chosen_has_the_language() {
    let (a, b) = (Heard::default(), Heard::default());
    let gateway = gateway(&a, &b, "").await;
    let said = |model: &str, speed: f64| {
        let body = json!({ "model": model, "input": ENGLISH, "language": "ar", "speed": speed });
        let gateway = &gateway;
        async move { say(gateway, &body).await }
    };

    let no_voice = said("a/m", 1.0).await;
    let no_model = said("zq-nothing", 1.0).await;
    let wrong_field = said("speak", 9.0).await;

    assert_eq!(no_voice.status().as_u16(), 400);
    assert_eq!(header(&no_voice, "x-speakmux-language").unwrap(), "ar");
    for response in [no_model, wrong_field] {
        assert_eq!(header(&response, "x-speakmux-language"), None);
    }
    gateway.stop().await.unwrap();
}

/// A language without the form of a code is used as it is and in no header:
/// it may be a secret, and no character of it can break an answer.
#[tokio::test]
async fn a_language_that_is_no_code_is_in_no_header_and_no_error() {
    let english = Heard::speaks(&["en"]);
    let any = Heard::default();
    let gateway = gateway(&any, &english, "").await;

    for language in ODD {
        let fields = [("model", "listen"), ("language", language)];
        for response in [
            speak(&gateway, "a/m", ENGLISH, Some(language)).await,
            speak(&gateway, "speak-2", ENGLISH, Some(language)).await,
            post(&gateway, form(&fields)).await,
        ] {
            let head = format!("{:?}", response.headers());
            assert_eq!(header(&response, "x-speakmux-language"), None);
            assert!(response.headers().get("x-evil").is_none());
            let answer = format!("{head}{}", response.text().await.unwrap());
            assert!(!answer.contains("marker"), "{language:?}: {answer}");
        }
    }
    let sent: Vec<_> = ODD.map(|language| Some(language.to_owned())).into();
    assert_eq!(languages(&any), sent);
    assert_eq!(english.spoken(), []);
    gateway.stop().await.unwrap();
}

/// For a transcription the language the client sends is the only one.
#[tokio::test]
async fn the_language_of_a_transcription_is_the_one_sent() {
    let english = Heard::speaks(&["en"]);
    let b = Heard::default();
    let gateway = gateway(&english, &b, "").await;
    let ask = |fields: &'static [(&str, &str)]| post(&gateway, form(fields));

    let none = ask(&[("model", "listen"), ("language", "")]).await;
    let chosen = ask(&[("model", "listen"), ("language", "ar-EG")]).await;
    let refused = ask(&[("model", "listen"), ("language", "hi")]).await;

    assert_eq!(header(&none, "x-speakmux-attempts").unwrap(), "a/m ok");
    assert_eq!(header(&none, "x-speakmux-language"), None);
    assert_eq!(header(&chosen, "x-speakmux-attempts").unwrap(), "b/m ok");
    assert_eq!(header(&chosen, "x-speakmux-language").unwrap(), "ar-EG");
    assert_eq!(header(&refused, "x-speakmux-language").unwrap(), "hi");
    let body = error_answer(refused, 400, "unsupported_language").await;
    assert_eq!(body["error"]["param"], "language");
    assert_eq!(english.transcribed(), [None]);
    assert_eq!(b.transcribed(), [Some("ar-EG".to_owned())]);
    gateway.stop().await.unwrap();
}

/// `Retry-After` and the attempts are those of the chain that ran: the
/// chain that was named has no key out of quota.
#[tokio::test]
async fn retry_after_comes_from_the_chain_that_ran() {
    let a = Heard::default();
    let spent = Heard::out_of_quota();
    let gateway = gateway(&a, &spent, "").await;

    let speech = speak(&gateway, "speak", GUJARATI, None).await;
    let clip = post(&gateway, form(&[("model", "listen"), ("language", "ar")])).await;

    for response in [speech, clip] {
        let wait = header(&response, "retry-after").expect("a wait");
        assert!((1..=30).contains(&wait.parse::<u64>().unwrap()), "{wait}");
        let attempts = header(&response, "x-speakmux-attempts").unwrap();
        assert!(!attempts.contains("a/m"), "{attempts}");
        let body: Value = error_answer(response, 429, "provider_quota").await;
        assert_eq!(body["error"]["param"], Value::Null);
    }
    assert!(a.spoken().is_empty() && a.transcribed().is_empty());
    gateway.stop().await.unwrap();
}
