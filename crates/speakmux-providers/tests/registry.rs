//! The provider registry: building providers by kind, and building every
//! target of a configuration.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use bytes::Bytes;
use serde_json::json;
use speakmux_core::config::{Config, load};
use speakmux_core::speech::{
    AudioFormat, AudioInput, Credential, ErrorKind, ProviderContext, SttDetail, SttRequest,
    TtsRequest, http_client,
};
use speakmux_core::testkit::{Recording, replay};
use speakmux_providers::registry::{Built, RegistryErrorKind, build, kinds, targets};
use url::Url;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

/// The start of a WAV file, used as the clip and as synthesized audio.
const WAV: &[u8] = b"RIFF\x24\x00\x00\x00WAVEfmt ";

/// A kind shaped like a key: mixed case, so not an ordinary name.
const KEY_SHAPED: &str = "gsk_Live0123456789abcdefABCDEF";

fn context() -> ProviderContext {
    ProviderContext::new(
        http_client().unwrap(),
        Credential::new("zq-context-key".to_owned()),
    )
}

fn config(text: &str) -> Config {
    load(text, "config.toml").unwrap()
}

fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

fn stt_request() -> SttRequest {
    SttRequest {
        model: "whisper-test".into(),
        audio: AudioInput {
            bytes: Bytes::from_static(WAV),
            format: AudioFormat::Wav,
        },
        language: None,
        prompt: None,
        detail: SttDetail::Text,
    }
}

fn tts_request(format: AudioFormat) -> TtsRequest {
    TtsRequest {
        model: "canopylabs/orpheus-v1-english".into(),
        input: "Hello there.".into(),
        voice: "autumn".into(),
        language: None,
        format,
        speed: None,
        instructions: None,
    }
}

fn answer(content_type: &str, body: &[u8]) -> Recording {
    Recording {
        name: "handwritten".into(),
        status: 200,
        headers: vec![("content-type".to_owned(), content_type.to_owned())],
        body: Bytes::copy_from_slice(body),
        note: None,
    }
}

/// Matches a request with exactly one `authorization` header, whose value is
/// exactly `expected`.
fn authorization_is(expected: &'static str) -> impl Fn(&Request) -> bool {
    move |request: &Request| {
        let sent: Vec<&[u8]> = request
            .headers
            .get_all("authorization")
            .iter()
            .map(|value| value.as_bytes())
            .collect();
        sent == [expected.as_bytes()]
    }
}

/// Both sides of `built`: every kind of today serves both.
fn assert_both_sides(built: &Built) {
    assert!(built.stt.is_some());
    assert!(built.tts.is_some());
}

#[test]
fn kinds_lists_the_table() {
    assert_eq!(
        kinds(),
        [
            "deepgram",
            "gemini",
            "gnani",
            "groq",
            "local",
            "openai",
            "openai_compatible",
            "sarvam"
        ]
    );
}

#[test]
fn each_kind_builds() {
    let base_url = Url::parse("http://127.0.0.1:9/v1").unwrap();

    assert_both_sides(&build("groq", None, context()).unwrap());
    assert_both_sides(&build("openai_compatible", Some(&base_url), context()).unwrap());
    assert_both_sides(&build("deepgram", None, context()).unwrap());
    assert_both_sides(&build("gemini", None, context()).unwrap());
    assert_both_sides(&build("gnani", None, context()).unwrap());
}

#[test]
fn an_unknown_kind_is_an_error_that_lists_the_known_kinds() {
    let error = build("no_such_kind", None, context()).unwrap_err();

    assert_eq!(error.kind(), RegistryErrorKind::UnknownKind);
    assert_eq!(error.entry(), None);
    assert!(error.message().contains("`no_such_kind`"), "{error}");
    for known in kinds() {
        assert!(error.message().contains(&format!("`{known}`")), "{error}");
    }
    assert_eq!(error.to_string(), error.message());
}

#[test]
fn an_unknown_kind_that_may_be_a_secret_is_not_repeated() {
    let error = build(KEY_SHAPED, None, context()).unwrap_err();

    assert_eq!(error.kind(), RegistryErrorKind::UnknownKind);
    assert!(error.message().contains("not shown"), "{error}");
    assert!(error.message().contains("`groq`"), "{error}");
    assert!(!format!("{error} {error:?}").contains(KEY_SHAPED));
}

#[test]
fn a_base_url_is_needed_by_one_kind_and_refused_by_the_other() {
    let base_url = Url::parse("http://127.0.0.1:9/v1").unwrap();

    let error = build("openai_compatible", None, context()).unwrap_err();
    assert_eq!(error.kind(), RegistryErrorKind::BaseUrlMissing);
    assert!(error.message().contains("base_url"), "{error}");
    assert!(error.message().contains("openai_compatible"), "{error}");

    let error = build("groq", Some(&base_url), context()).unwrap_err();
    assert_eq!(error.kind(), RegistryErrorKind::BaseUrlNotAllowed);
    assert!(error.message().contains("base_url"), "{error}");
    assert!(error.message().contains("groq"), "{error}");
    assert!(!error.message().contains("127.0.0.1"), "{error}");
}

#[test]
fn an_error_never_shows_the_credential_of_the_context() {
    for error in [
        build("no_such_kind", None, context()).unwrap_err(),
        build("openai_compatible", None, context()).unwrap_err(),
    ] {
        assert!(!format!("{error} {error:?}").contains("zq-context-key"));
    }
    let built = build("groq", None, context()).unwrap();
    assert!(!format!("{built:?}").contains("zq-context-key"));
}

#[tokio::test]
async fn two_credentials_give_two_targets_that_send_different_keys() {
    let server = MockServer::start().await;
    for (key, heard) in [("Bearer zq-key-one", "one"), ("Bearer zq-key-two", "two")] {
        Mock::given(method("POST"))
            .and(path("/v1/audio/transcriptions"))
            .and(authorization_is(key))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "text": heard })))
            .mount(&server)
            .await;
    }
    let config = config(&format!(
        "[providers.local]\nkind = \"openai_compatible\"\nbase_url = \"{}/v1\"\n\
         credentials = [\"env:KEY_ONE\", \"env:KEY_TWO\"]\n",
        server.uri()
    ));
    let env = env(&[("KEY_ONE", "zq-key-one"), ("KEY_TWO", " zq-key-two\n")]);

    let targets = targets(&config, &env).unwrap();
    let local = targets.get("local").unwrap();

    assert_eq!(local.len(), 2);
    let mut heard = Vec::new();
    for built in local {
        let stt = built.stt.as_ref().unwrap();
        heard.push(stt.transcribe(stt_request()).await.unwrap().text);
    }
    assert_eq!(heard, ["one", "two"]);
    let debug = format!("{targets:?} {local:?}");
    assert!(debug.contains("local"), "{debug}");
    assert!(!debug.contains("zq-key"), "{debug}");
}

#[tokio::test]
async fn an_openai_compatible_entry_sends_under_its_base_url() {
    let heard = replay(&answer("application/json", br#"{"text":"hello"}"#)).await;
    let spoken = replay(&answer("audio/wav", WAV)).await;
    let config = config(&format!(
        "[providers.ears]\nkind = \"openai_compatible\"\nbase_url = \"{}\"\n\
         credentials = [\"env:EARS_KEY\"]\n\
         [providers.mouth]\nkind = \"openai_compatible\"\nbase_url = \"{}\"\n\
         credentials = [\"env:MOUTH_KEY\"]\n",
        heard.url(),
        spoken.url()
    ));
    let env = env(&[("EARS_KEY", "zq-ears"), ("MOUTH_KEY", "zq-mouth")]);
    let targets = targets(&config, &env).unwrap();

    let ears = targets.get("ears").unwrap()[0].stt.clone().unwrap();
    let transcript = ears.transcribe(stt_request()).await.unwrap();
    let mouth = targets.get("mouth").unwrap()[0].tts.clone().unwrap();
    let speech = mouth
        .synthesize(tts_request(AudioFormat::Wav))
        .await
        .unwrap();

    assert_eq!(transcript.text, "hello");
    assert_eq!(speech.audio.as_ref(), WAV);
    let seen = heard.last_request().unwrap();
    assert_eq!(seen.method, "POST");
    assert_eq!(seen.path, "/v1/audio/transcriptions");
    assert!(seen.header_names.contains(&"authorization".to_owned()));
    assert_eq!(spoken.last_request().unwrap().path, "/v1/audio/speech");
}

/// A `groq` entry always talks to Groq's own address, and the registry has
/// no way to point it elsewhere, so no test here sees a request of it. What
/// is checked offline is that the entry builds, serves both sides, and is
/// Groq's adapter with Groq's options: it lists Groq's voices and refuses,
/// before sending anything, a format Groq does not return. The path of its
/// requests is covered by the adapter's own replayed tests.
#[tokio::test]
async fn a_groq_entry_builds_under_its_own_name_and_under_another() {
    let config = config(
        "[providers.groq]\ncredentials = [\"env:GROQ_KEY\"]\n\
         [providers.groq-work]\nkind = \"groq\"\ncredentials = [\"env:WORK_KEY\"]\n",
    );
    let env = env(&[("GROQ_KEY", "zq-groq"), ("WORK_KEY", "zq-work")]);

    let targets = targets(&config, &env).unwrap();

    for entry in ["groq", "groq-work"] {
        let built = targets.get(entry).unwrap();
        assert_eq!(built.len(), 1, "{entry}");
        assert_both_sides(&built[0]);
        let tts = built[0].tts.as_ref().unwrap();

        let voices = tts.voices("canopylabs/orpheus-v1-english").await.unwrap();
        assert!(voices.iter().any(|voice| voice.id == "autumn"), "{entry}");

        let refused = tts
            .synthesize(tts_request(AudioFormat::Mp3))
            .await
            .unwrap_err();
        assert_eq!(refused.kind(), ErrorKind::UnsupportedCapability, "{entry}");
        assert_eq!(refused.status(), None, "{entry}");
    }
}

#[test]
fn targets_gives_the_entries_in_name_order() {
    let config = config(
        "[providers.zulu]\nkind = \"groq\"\ncredentials = [\"env:A\", \"env:B\", \"env:C\"]\n\
         [providers.alpha]\nkind = \"groq\"\ncredentials = [\"env:A\"]\n",
    );
    let env = env(&[("A", "a"), ("B", "b"), ("C", "c")]);

    let targets = targets(&config, &env).unwrap();

    let sizes: Vec<_> = targets
        .entries()
        .map(|(name, built)| (name, built.len()))
        .collect();
    assert_eq!(sizes, [("alpha", 1), ("zulu", 3)]);
    assert!(targets.get("missing").is_none());
}

#[test]
fn a_configuration_without_providers_has_no_targets() {
    let targets = targets(&config(""), &env(&[])).unwrap();

    assert_eq!(targets.entries().count(), 0);
}

#[test]
fn a_variable_that_is_not_set_is_an_error_that_names_it() {
    let config = config("[providers.groq]\ncredentials = [\"env:SET_KEY\", \"env:UNSET_KEY\"]\n");
    let env = env(&[("SET_KEY", "zq-secret-one"), ("OTHER", "zq-secret-two")]);

    let errors = targets(&config, &env).unwrap_err();

    assert_eq!(errors.errors().len(), 1);
    let error = &errors.errors()[0];
    assert_eq!(error.kind(), RegistryErrorKind::SecretNotSet);
    assert_eq!(error.entry(), Some("groq"));
    assert!(error.message().contains("`UNSET_KEY`"), "{error}");
    assert!(error.to_string().contains("`groq`"), "{error}");
    assert!(!format!("{errors} {errors:?}").contains("zq-secret"));

    let empty = self::env(&[("SET_KEY", "zq-secret-one"), ("UNSET_KEY", " \n")]);
    let errors = targets(&config, &empty).unwrap_err();
    assert_eq!(errors.errors()[0].kind(), RegistryErrorKind::SecretNotSet);
}

#[test]
fn every_problem_of_every_entry_is_reported() {
    let config = config(
        "[providers.a-groq]\nkind = \"groq\"\ncredentials = [\"env:A_ONE\", \"env:A_TWO\"]\n\
         [providers.b-unknown]\ncredentials = [\"env:A_ONE\"]\n\
         [providers.c-local]\nkind = \"openai_compatible\"\ncredentials = [\"env:C_KEY\"]\n\
         [providers.d-groq]\nkind = \"groq\"\nbase_url = \"https://example.com/v1\"\n\
         credentials = [\"env:A_ONE\"]\n",
    );
    let env = env(&[("A_ONE", "zq-secret-one")]);

    let errors = targets(&config, &env).unwrap_err();

    let found: Vec<_> = errors
        .errors()
        .iter()
        .map(|error| (error.entry().unwrap(), error.kind()))
        .collect();
    assert_eq!(
        found,
        [
            ("a-groq", RegistryErrorKind::SecretNotSet),
            ("b-unknown", RegistryErrorKind::UnknownKind),
            ("c-local", RegistryErrorKind::BaseUrlMissing),
            ("c-local", RegistryErrorKind::SecretNotSet),
            ("d-groq", RegistryErrorKind::BaseUrlNotAllowed),
        ]
    );
    let printed = errors.to_string();
    assert_eq!(printed.lines().count(), 5, "{printed}");
    assert!(
        printed.lines().all(|line| line.starts_with("provider `")),
        "{printed}"
    );
    assert!(printed.contains("`A_TWO`"), "{printed}");
    assert!(!format!("{printed} {errors:?}").contains("zq-secret"));
    assert_eq!(errors.into_iter().count(), 5);
}
