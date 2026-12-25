//! The registry from the inside: the check that needs no credential, the
//! error of an adapter that cannot be built, and the table against the
//! provider folders.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use speakmux_core::config::ChainKind;
use speakmux_core::speech::{Credential, ErrorKind, ProviderContext, ProviderError, http_client};
use url::Url;

use super::{
    Builder, Ready, RegistryErrorKind, Sides, TABLE, build, check, kinds, lists_per_key, sides,
    usable_models,
};

/// A kind no adapter has.
const UNKNOWN: &str = "no_such_kind";

/// A kind shaped like a key: mixed case, so not an ordinary name.
const KEY_SHAPED: &str = "gsk_Live0123456789abcdefABCDEF";

fn context() -> ProviderContext {
    ProviderContext::new(
        http_client().unwrap(),
        Credential::new("zq-context-key".to_owned()),
    )
}

fn base_url() -> Url {
    Url::parse("http://127.0.0.1:9/v1").unwrap()
}

#[test]
fn check_accepts_each_kind_with_the_base_url_it_takes() {
    assert_eq!(check("deepgram", None), Ok(()));
    assert_eq!(check("gemini", None), Ok(()));
    assert_eq!(check("groq", None), Ok(()));
    assert_eq!(check("openai_compatible", Some(&base_url())), Ok(()));
}

/// The sides a kind declares are the sides its adapter is built with, for
/// every kind of the table: the declaration cannot drift from the adapter.
/// Building an adapter sends nothing.
#[test]
fn every_kind_declares_the_sides_its_adapter_is_built_with() {
    assert!(!TABLE.is_empty());
    for kind in TABLE {
        let base_url = match kind.builder {
            Builder::Fixed(..) => None,
            Builder::AtBaseUrl(_) => Some(base_url()),
        };

        let built = build(kind.name, base_url.as_ref(), context()).unwrap();

        let served = Sides {
            stt: built.stt.is_some(),
            tts: built.tts.is_some(),
        };
        assert_eq!(sides(kind.name), Some(served), "{}", kind.name);
        assert_eq!(kind.sides, served, "{}", kind.name);
    }
}

#[test]
fn the_sides_of_a_kind_are_known_without_building_it() {
    for kind in kinds() {
        let expected = match *kind {
            "openai" | "local" => Sides::STT,
            _ => Sides::BOTH,
        };
        assert_eq!(sides(kind), Some(expected), "{kind}");
    }
    assert_eq!(sides(UNKNOWN), None);
    assert_eq!(sides(""), None);
    assert_eq!(sides(KEY_SHAPED), None);
}

#[test]
fn a_chain_can_use_a_provider_that_serves_its_side() {
    let only_stt = Sides {
        stt: true,
        tts: false,
    };
    let only_tts = Sides {
        stt: false,
        tts: true,
    };

    assert!(only_stt.serves(ChainKind::Stt) && !only_stt.serves(ChainKind::Tts));
    assert!(only_tts.serves(ChainKind::Tts) && !only_tts.serves(ChainKind::Stt));
    assert!(Sides::BOTH.serves(ChainKind::Stt) && Sides::BOTH.serves(ChainKind::Tts));
}

#[test]
fn check_reports_what_build_reports() {
    let base_url = base_url();
    let cases = [
        (UNKNOWN, None, RegistryErrorKind::UnknownKind),
        (UNKNOWN, Some(&base_url), RegistryErrorKind::UnknownKind),
        (KEY_SHAPED, None, RegistryErrorKind::UnknownKind),
        ("openai_compatible", None, RegistryErrorKind::BaseUrlMissing),
        (
            "groq",
            Some(&base_url),
            RegistryErrorKind::BaseUrlNotAllowed,
        ),
    ];
    #[cfg(not(feature = "fake-addresses"))]
    let cases = [
        cases.as_slice(),
        &[
            (
                "deepgram",
                Some(&base_url),
                RegistryErrorKind::BaseUrlNotAllowed,
            ),
            (
                "gemini",
                Some(&base_url),
                RegistryErrorKind::BaseUrlNotAllowed,
            ),
        ],
    ]
    .concat();
    for (kind, base_url, expected) in cases {
        let checked = check(kind, base_url).unwrap_err();

        assert_eq!(checked.kind(), expected, "{kind}");
        assert_eq!(checked.entry(), None);
        assert_eq!(checked, build(kind, base_url, context()).unwrap_err());
        assert!(!format!("{checked} {checked:?}").contains("127.0.0.1"));
        assert!(!format!("{checked} {checked:?}").contains(KEY_SHAPED));
    }
}

#[test]
fn an_unknown_kind_is_repeated_only_when_it_is_short() {
    let shortest_hidden = "k".repeat(33);
    let error = check(&shortest_hidden, None).unwrap_err();
    assert!(error.message().contains("not shown"), "{error}");
    assert!(!error.message().contains(&shortest_hidden), "{error}");

    let longest_shown = "k".repeat(32);
    let error = check(&longest_shown, None).unwrap_err();
    assert!(error.message().contains(&longest_shown), "{error}");
}

#[test]
fn an_adapter_that_cannot_be_built_is_an_adapter_error() {
    fn refuses(_: ProviderContext) -> Result<super::Built, ProviderError> {
        Err(ProviderError::new(
            ErrorKind::InvalidRequest,
            "the options do not fit",
        ))
    }
    fn refuses_at(_: Url, context: ProviderContext) -> Result<super::Built, ProviderError> {
        refuses(context)
    }
    let base_url = base_url();

    for ready in [
        Ready::Fixed(refuses),
        Ready::AtBaseUrl(refuses_at, &base_url),
    ] {
        let error = ready.build(context()).unwrap_err();

        assert_eq!(error.kind(), RegistryErrorKind::Adapter);
        assert_eq!(error.entry(), None);
        assert!(error.message().contains("could not be built"), "{error}");
        assert!(error.message().contains("the options do not fit"));
        assert!(!format!("{error} {error:?}").contains("zq-context-key"));
        assert!(!format!("{error} {error:?}").contains("127.0.0.1"));
    }
}

/// The folders next to this file that hold a `provider.toml`.
fn provider_folders() -> BTreeSet<String> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    fs::read_dir(source)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.join("provider.toml").is_file())
        .map(|path| path.file_name().unwrap().to_str().unwrap().to_owned())
        .collect()
}

#[test]
fn every_provider_folder_has_a_kind_and_every_kind_a_folder() {
    let folders = provider_folders();
    let kinds: BTreeSet<String> = kinds().iter().map(|kind| (*kind).to_owned()).collect();

    assert!(!folders.is_empty());
    assert_eq!(
        folders, kinds,
        "a folder with a `provider.toml` needs an entry of the same name in the registry's \
         table, and the reverse"
    );
}

/// The manifest each kind embeds is the file the manifest checker reads,
/// byte for byte, it parses, and its id is the kind.
#[test]
fn every_embedded_manifest_is_the_file_the_checker_reads_and_parses() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for kind in TABLE {
        let on_disk = fs::read_to_string(source.join(kind.name).join("provider.toml")).unwrap();
        assert_eq!(kind.manifest, on_disk, "{}", kind.name);
        let parsed = speakmux_core::manifest::parse(kind.manifest).unwrap();
        assert_eq!(parsed.id, kind.name);
        assert_eq!(super::manifest(kind.name), Some(&parsed));
    }
}

#[test]
fn a_listed_model_has_its_price_and_a_user_model_has_none() {
    let price = super::price(
        "groq",
        ChainKind::Stt,
        "whisper-large-v3-turbo",
        crate::registry::PRICED_ON,
    )
    .unwrap();
    assert!(price.source.starts_with("https://"));
    assert!(
        super::cost(
            price,
            speakmux_core::manifest::Kind::Stt,
            Some(3_600.0),
            None
        )
        .unwrap()
            > 0.0
    );

    assert!(
        super::price(
            "groq",
            ChainKind::Tts,
            "whisper-large-v3-turbo",
            crate::registry::PRICED_ON
        )
        .is_none()
    );
    assert!(
        super::price(
            "openai_compatible",
            ChainKind::Stt,
            "whisper-small",
            crate::registry::PRICED_ON
        )
        .is_none()
    );
    assert!(
        super::price(
            "no_such_kind",
            ChainKind::Stt,
            "whisper-small",
            crate::registry::PRICED_ON
        )
        .is_none()
    );
}

/// A build with `fake-addresses` builds Deepgram and Gemini at a base URL,
/// for the browser tests' fake service; Groq still has a fixed address.
#[cfg(feature = "fake-addresses")]
#[test]
fn a_fake_address_is_taken_by_deepgram_and_gemini_only_with_the_feature() {
    let base_url = base_url();
    for kind in ["deepgram", "gemini"] {
        assert!(check(kind, Some(&base_url)).is_ok(), "{kind}");
        assert!(build(kind, Some(&base_url), context()).is_ok(), "{kind}");
    }
    assert_eq!(
        check("groq", Some(&base_url)).unwrap_err().kind(),
        RegistryErrorKind::BaseUrlNotAllowed
    );
}

#[test]
fn a_key_may_use_the_listed_models_its_manifest_lists_with_their_sides() {
    use speakmux_core::speech::OfferedModel;

    let groq = usable_models(
        "groq",
        &[
            OfferedModel::named("llama-3.3-70b-versatile"),
            OfferedModel::named("whisper-large-v3-turbo"),
            OfferedModel::named("canopylabs/orpheus-v1-english"),
        ],
    );
    assert_eq!(
        groq,
        [
            OfferedModel::on("whisper-large-v3-turbo", ChainKind::Stt),
            OfferedModel::on("canopylabs/orpheus-v1-english", ChainKind::Tts),
        ]
    );
    let mut aura = OfferedModel::on("aura-2", ChainKind::Tts);
    aura.voices = vec!["aura-2-thalia-en".into()];
    let deepgram = usable_models(
        "deepgram",
        &[
            aura.clone(),
            OfferedModel::on("nova-3-general", ChainKind::Stt),
            OfferedModel::on("aura-2", ChainKind::Stt),
        ],
    );
    assert_eq!(deepgram, [aura], "a model on another side does not count");
    let own = [OfferedModel::named("whisper-small")];
    assert_eq!(usable_models("openai_compatible", &own), own);
    assert_eq!(usable_models("nope", &own), []);
    assert!(lists_per_key("groq"));
    assert!(lists_per_key("deepgram"));
    assert!(lists_per_key("openai_compatible"));
    assert!(!lists_per_key("gemini"));
    assert!(!lists_per_key("nope"));
}
