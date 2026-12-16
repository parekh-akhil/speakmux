//! The language of a request and the chain that runs it: the part alone.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::config::{ChainConfig, ChainKind, Config, LanguageConfig, load};
use speakmux_core::routing::language::{Choice, Language, Named, Request, Source, choose};

const FILE: &str = r#"
[providers.groq]
credentials = ["env:K1"]

[server.auth]
enabled = false

[language.scripts]
devanagari = "hi"
gujarati = "gu"

[chains.speak]
kind = "tts"
deadline_ms = 1000
default_voice = "narrator"
default_language = "en"
[[chains.speak.steps]]
targets = ["groq/m"]
[chains.speak.languages]
ar = "speak-arabic"
ar-SA = "speak-saudi"
hi-IN = "speak-hindi"
gu = "speak-gujarati"
en = "speak-arabic"

[chains.speak-arabic]
kind = "tts"
deadline_ms = 1000
default_voice = "abdullah"
[[chains.speak-arabic.steps]]
targets = ["groq/m"]

[chains.speak-saudi]
kind = "tts"
deadline_ms = 1000
[[chains.speak-saudi.steps]]
targets = ["groq/m"]

[chains.speak-hindi]
kind = "tts"
deadline_ms = 1000
default_voice = "asha"
[[chains.speak-hindi.steps]]
targets = ["groq/m"]

[chains.speak-gujarati]
kind = "tts"
deadline_ms = 1000
[[chains.speak-gujarati.steps]]
targets = ["groq/m"]

[chains.plain]
kind = "tts"
deadline_ms = 1000
[[chains.plain.steps]]
targets = ["groq/m"]

[chains.hear]
kind = "stt"
deadline_ms = 1000
[[chains.hear.steps]]
targets = ["groq/m"]
[chains.hear.languages]
ar = "hear-arabic"

[chains.hear-arabic]
kind = "stt"
deadline_ms = 1000
[[chains.hear-arabic.steps]]
targets = ["groq/m"]
"#;

const HINDI: &str = "नमस्ते दुनिया, यह एक परीक्षा है";
const GUJARATI: &str = "નમસ્તે દુનિયા, આ એક કસોટી છે";
const ENGLISH: &str = "Hello world, this is a test";

fn config() -> Config {
    load(FILE, "config.toml").unwrap()
}

/// What a request for the chain `name` gets: sent language, text to speak.
fn speak<'a>(config: &'a Config, name: &'a str, sent: Option<&'a str>, text: &str) -> Choice<'a> {
    choose_for(config, name, sent, Request::Speech(text))
}

fn choose_for<'a>(
    config: &'a Config,
    name: &'a str,
    sent: Option<&'a str>,
    request: Request<'_>,
) -> Choice<'a> {
    let chain = &config.chains[name];
    choose(
        Named::Chain(name, chain),
        sent,
        request,
        &config.language,
        |other| config.chains.get(other),
    )
}

fn language(choice: &Choice<'_>) -> Option<(String, Source)> {
    choice
        .language
        .map(|found| (found.code.to_owned(), found.source))
}

fn sent(code: &str) -> Option<(String, Source)> {
    Some((code.to_owned(), Source::Sent))
}

#[test]
fn the_language_sent_comes_before_the_one_found_and_the_default() {
    let config = config();

    let choice = speak(&config, "speak", Some("fr"), HINDI);

    assert_eq!(language(&choice), sent("fr"));
}

#[test]
fn the_language_found_comes_before_the_default() {
    let config = config();

    let choice = speak(&config, "speak", None, HINDI);

    assert_eq!(language(&choice), Some(("hi".to_owned(), Source::Found)));
}

#[test]
fn the_default_language_of_the_named_chain_comes_when_nothing_is_found() {
    let config = config();

    let choice = speak(&config, "speak", None, ENGLISH);

    assert_eq!(language(&choice), Some(("en".to_owned(), Source::Default)));
}

#[test]
fn a_request_with_no_language_at_all_has_none_and_runs_the_named_chain() {
    let config = config();

    let choice = speak(&config, "plain", None, ENGLISH);

    assert_eq!(choice.language, None);
    assert_eq!(choice.chain, "plain");
    assert_eq!(choice.default_voice, None);
}

#[test]
fn an_empty_language_counts_as_not_sent() {
    let config = config();

    let found = speak(&config, "speak", Some(""), HINDI);
    let default = speak(&config, "speak", Some(""), ENGLISH);

    assert_eq!(language(&found), Some(("hi".to_owned(), Source::Found)));
    assert_eq!(language(&default), Some(("en".to_owned(), Source::Default)));
}

#[test]
fn a_chain_for_the_language_sent_is_the_one_that_runs() {
    let config = config();

    let choice = speak(&config, "speak", Some("ar"), ENGLISH);

    assert_eq!(choice.chain, "speak-arabic");
    assert_eq!(language(&choice), sent("ar"));
}

#[test]
fn a_chain_for_the_language_found_is_the_one_that_runs() {
    let config = config();

    let choice = speak(&config, "speak", None, GUJARATI);

    assert_eq!(choice.chain, "speak-gujarati");
    assert_eq!(language(&choice), Some(("gu".to_owned(), Source::Found)));
}

#[test]
fn a_chain_for_the_default_language_is_the_one_that_runs() {
    let config = config();

    let choice = speak(&config, "speak", None, ENGLISH);

    assert_eq!(choice.chain, "speak-arabic");
}

#[test]
fn the_whole_code_is_looked_up_before_its_first_part() {
    let config = config();

    let saudi = speak(&config, "speak", Some("AR-sa"), ENGLISH);
    let other = speak(&config, "speak", Some("ar-EG"), ENGLISH);

    assert_eq!(saudi.chain, "speak-saudi");
    assert_eq!(other.chain, "speak-arabic");
    assert_eq!(language(&saudi), sent("AR-sa"));
}

#[test]
fn a_first_part_does_not_find_a_key_with_a_region() {
    let config = config();

    let narrow = speak(&config, "speak", Some("hi"), HINDI);
    let wide = speak(&config, "speak", Some("hi-IN"), HINDI);
    let other = speak(&config, "speak", Some("hi-US"), HINDI);

    assert_eq!(narrow.chain, "speak");
    assert_eq!(wide.chain, "speak-hindi");
    assert_eq!(other.chain, "speak");
}

#[test]
fn a_language_with_no_match_runs_the_named_chain_with_its_own_voice() {
    let config = config();

    let choice = speak(&config, "speak", Some("fr"), ENGLISH);

    assert_eq!(choice.chain, "speak");
    assert_eq!(choice.default_voice, Some("narrator"));
    assert_eq!(language(&choice), sent("fr"));
}

#[test]
fn the_default_voice_is_that_of_the_chain_that_runs() {
    let config = config();

    let choice = speak(&config, "speak", Some("ar"), ENGLISH);

    assert_eq!(choice.chain, "speak-arabic");
    assert_eq!(choice.default_voice, Some("abdullah"));
}

#[test]
fn a_chosen_chain_without_a_default_voice_has_that_of_the_named_chain() {
    let config = config();

    let choice = speak(&config, "speak", Some("ar-SA"), ENGLISH);

    assert_eq!(choice.chain, "speak-saudi");
    assert_eq!(choice.default_voice, Some("narrator"));
}

#[test]
fn neither_chain_having_a_default_voice_gives_none() {
    let mut config = config();
    config.chains.get_mut("speak").unwrap().default_voice = None;

    let choice = speak(&config, "speak", Some("gu"), ENGLISH);

    assert_eq!(choice.chain, "speak-gujarati");
    assert_eq!(choice.default_voice, None);
}

#[test]
fn the_default_language_of_the_chosen_chain_is_not_looked_at() {
    let mut config = config();
    config
        .chains
        .get_mut("speak-arabic")
        .unwrap()
        .default_language = Some("de".to_owned());

    let choice = speak(&config, "speak", Some("ar"), ENGLISH);

    assert_eq!(language(&choice), sent("ar"));
}

#[test]
fn the_chosen_chain_is_not_looked_at_for_languages_again() {
    let mut config = config();
    let hop: ChainConfig = config.chains["hear"].clone();
    let mut loop_back = config.chains["speak-arabic"].clone();
    loop_back.languages = hop.languages;
    config.chains.insert("speak-arabic".to_owned(), loop_back);

    let choice = speak(&config, "speak", Some("ar"), ENGLISH);

    assert_eq!(choice.chain, "speak-arabic");
}

#[test]
fn a_chain_the_lookup_does_not_know_leaves_the_voice_of_the_named_chain() {
    let config = config();
    let chain = &config.chains["speak"];

    let choice = choose(
        Named::Chain("speak", chain),
        Some("ar"),
        Request::Speech(ENGLISH),
        &config.language,
        |_| None,
    );

    assert_eq!(choice.chain, "speak-arabic");
    assert_eq!(choice.default_voice, Some("narrator"));
}

#[test]
fn detection_off_leaves_the_sent_and_the_default_language() {
    let mut config = config();
    config.language = LanguageConfig {
        detect: false,
        ..config.language
    };

    let found = speak(&config, "speak", None, HINDI);
    let sent_one = speak(&config, "speak", Some("ar"), HINDI);

    assert_eq!(language(&found), Some(("en".to_owned(), Source::Default)));
    assert_eq!(language(&sent_one), sent("ar"));
    assert_eq!(sent_one.chain, "speak-arabic");
}

#[test]
fn a_language_sent_is_used_whatever_the_text_is() {
    let config = config();

    let choice = speak(&config, "speak", Some("en-GB"), HINDI);

    assert_eq!(language(&choice), sent("en-GB"));
    assert_eq!(choice.chain, "speak-arabic");
}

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
