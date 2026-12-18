//! The language of a transcription, of a request that names a model
//! directly, and of a code the client sent in an odd form.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_language_common;

use routing_language_common::{ENGLISH, HINDI, choose_for, config, language, sent};
use speakmux_core::config::ChainKind;
use speakmux_core::routing::language::{Language, Named, Request, Source, choose};

#[test]
fn transcription_has_only_the_language_sent() {
    let config = config();

    let none = choose_for(&config, "hear", None, Request::Transcription);
    let asked = choose_for(&config, "hear", Some("ar"), Request::Transcription);
    let empty = choose_for(&config, "hear", Some(""), Request::Transcription);

    assert_eq!(none.language, None);
    assert_eq!(none.chain, "hear");
    assert_eq!(language(&asked), sent("ar"));
    assert_eq!(asked.chain, "hear-arabic");
    assert_eq!(empty.language, None);
    assert_eq!(empty.chain, "hear");
}

#[test]
fn transcription_has_neither_a_default_language_nor_a_default_voice() {
    let mut config = config();
    let hear = config.chains.get_mut("hear").unwrap();
    hear.default_language = Some("en".to_owned());
    hear.default_voice = Some("narrator".to_owned());

    let choice = choose_for(&config, "hear", None, Request::Transcription);

    assert_eq!(choice.language, None);
    assert_eq!(choice.default_voice, None);
    assert_eq!(config.chains["hear"].kind, ChainKind::Stt);
}

#[test]
fn a_model_named_directly_has_the_language_sent_or_found_only() {
    let config = config();
    let direct = |sent: Option<&'static str>, request: Request<'static>| {
        choose(
            Named::Direct("groq/m"),
            sent,
            request,
            &config.language,
            |_| None,
        )
    };

    let asked = direct(Some("ar"), Request::Speech(HINDI));
    let found = direct(None, Request::Speech(HINDI));
    let none = direct(None, Request::Speech(ENGLISH));
    let heard = direct(None, Request::Transcription);

    assert_eq!(language(&asked), sent("ar"));
    assert_eq!(language(&found), Some(("hi".to_owned(), Source::Found)));
    assert_eq!(none.language, None);
    assert_eq!(heard.language, None);
    for choice in [asked, found, none, heard] {
        assert_eq!(choice.chain, "groq/m");
        assert_eq!(choice.default_voice, None);
    }
}

#[test]
fn a_model_named_directly_does_not_look_at_any_chain() {
    let config = config();
    let looked = std::cell::Cell::new(false);

    let choice = choose(
        Named::Direct("groq/m"),
        Some("ar"),
        Request::Speech(ENGLISH),
        &config.language,
        |_| {
            looked.set(true);
            None
        },
    );

    assert_eq!(choice.chain, "groq/m");
    assert!(!looked.get());
}

#[test]
fn an_odd_code_from_the_client_is_kept_as_sent_and_matches_by_its_first_part() {
    let config = config();
    let cases = [
        ("not a code", "speak"),
        ("-", "speak"),
        ("ar-", "speak-arabic"),
        ("AR_sa", "speak"),
        ("ar-\u{0}", "speak-arabic"),
        ("हिन्दी", "speak"),
        (" ar", "speak"),
    ];
    for (code, chain) in cases {
        let choice = choose_for(&config, "speak", Some(code), Request::Speech(ENGLISH));

        assert_eq!(language(&choice), sent(code), "{code:?}");
        assert_eq!(choice.chain, chain, "{code:?}");
    }
    let long = "x".repeat(10_000);
    let choice = choose_for(&config, "speak", Some(&long), Request::Speech(ENGLISH));
    assert_eq!(choice.chain, "speak");
}

#[test]
fn the_debug_output_has_no_text() {
    let config = config();
    let text = "secret-text-नमस्ते";

    let choice = choose_for(&config, "speak", None, Request::Speech(text));

    assert!(!format!("{choice:?}").contains("secret"));
    let request = format!("{:?}", Request::Speech(text));
    assert!(!request.contains("secret"), "{request}");
}

/// A code of the configuration may always be shown; one the client sent only
/// with the form of a code, since it may be a secret in the wrong field.
#[test]
fn a_language_sent_is_shown_only_with_the_form_of_a_code() {
    let language = |code, source| Language { code, source };

    for code in ["hi", "AR-sa", "zh-Hans-CN"] {
        assert_eq!(language(code, Source::Sent).shown(), Some(code));
    }
    for code in ["sk_live_0123", " ar", "ar-", "ar\r\nx: y", "हिन्दी", "\u{0}"] {
        assert_eq!(language(code, Source::Sent).shown(), None, "{code:?}");
    }
    for source in [Source::Found, Source::Default] {
        assert_eq!(language("hi", source).shown(), Some("hi"));
    }
}
