//! The language of a request and the chain that runs it: the part alone.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_language_common;

use routing_language_common::{ENGLISH, GUJARATI, HINDI, config, language, sent, speak};
use speakmux_core::config::{ChainConfig, LanguageConfig};
use speakmux_core::routing::language::{Named, Request, Source, choose};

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
