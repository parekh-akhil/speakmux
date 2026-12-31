//! What a model on this computer is asked and what is refused before one is
//! started, with a stand-in for the process that runs it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "speech_tests.rs"]
mod speech;

use std::sync::{Arc, Mutex};

use bytes::Bytes;
use speakmux_core::config::{ChainKind, LOCAL_KIND, LanguageConfig, LocalConfig, load};
use speakmux_core::manifest::{Kind, Model as Listed};
use speakmux_core::routing::limits::{Limits, check_stt};
use speakmux_core::speech::{
    AudioFormat, AudioInput, ErrorKind, ProviderError, Refusal, SttDetail, SttProvider, SttRequest,
    Transcript,
};
use speakmux_local::host::Host;
use speakmux_local::models::{MODELS, Side};
use speakmux_local::shelf::Shelf;
use speakmux_local::testkit::{SMALL_MODELS, StandIn, put};
use speakmux_local::wire::{Answer, Ask, Why};
use tempfile::TempDir;

use super::{Local, Speech, WHISPER_LANGUAGES, run_with};
use crate::registry;

/// A gateway's models, with every one of them on this computer. The stand-in
/// fails as the recording says (`format`, `recording`, `long`, `model`, or
/// `end` for a process that ends), and hears any other as it is written. It
/// speaks a text as [`StandIn`] says, but for `Fail.` and `End.`.
struct Computer {
    local: Local,
    speech: Speech,
    asked: Arc<Mutex<Vec<Ask>>>,
    folder: TempDir,
}

fn computer() -> Computer {
    let folder = tempfile::tempdir().unwrap();
    let shelf = Shelf::new(folder.path().to_owned());
    for model in SMALL_MODELS {
        put(&shelf, model.name).unwrap();
    }
    let asked = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&asked);
    let answers = move |ask: &Ask, recording: &[u8]| {
        kept.lock().unwrap().push(ask.clone());
        let failed = |why| {
            Some(Answer::Failed {
                why,
                message: "said by the process".to_owned(),
            })
        };
        if let Ask::Speak(line) = ask {
            return match line.text.as_str() {
                "End." => None,
                "Fail." => failed(Why::Model),
                _ => Some(Answer::Spoken {
                    sample_rate: 44_100,
                }),
            };
        }
        match recording {
            b"format" => failed(Why::Format),
            b"recording" => failed(Why::Recording),
            b"long" => failed(Why::TooLong),
            b"model" => failed(Why::Model),
            b"end" => None,
            said => Some(Answer::Heard {
                text: String::from_utf8(said.to_vec()).unwrap(),
                language: Some("en".to_owned()),
                seconds: 2.5,
            }),
        }
    };
    let speech = Speech {
        host: Host::new(StandIn(answers)),
        models: SMALL_MODELS,
        shelf,
    };
    Computer {
        local: Local::new(speech.clone(), &LocalConfig::default()),
        speech,
        asked,
        folder,
    }
}

fn request(model: &str, recording: &'static str) -> SttRequest {
    SttRequest {
        model: model.to_owned(),
        audio: AudioInput {
            bytes: Bytes::from_static(recording.as_bytes()),
            format: AudioFormat::Wav,
        },
        language: None,
        prompt: None,
        detail: SttDetail::Text,
    }
}

impl Computer {
    async fn hear(&self, request: SttRequest) -> Result<Transcript, ProviderError> {
        self.local.transcribe(request).await
    }

    /// The refusal of `request`, for which no model was asked.
    async fn refusal(&self, request: SttRequest) -> ErrorKind {
        let error = self.hear(request).await.unwrap_err();
        assert!(error.refusal().is_some(), "{error}");
        assert!(self.asked.lock().unwrap().is_empty());
        error.kind()
    }
}

fn listed(model: &str) -> &'static Listed {
    let manifest = registry::manifest(LOCAL_KIND).unwrap();
    manifest
        .models
        .iter()
        .find(|listed| listed.id == model)
        .unwrap()
}

#[tokio::test]
async fn cap_stt_sync() {
    let heard = computer()
        .hear(request("whisper-turbo", "good morning"))
        .await
        .unwrap();

    assert_eq!(heard.text, "good morning");
    assert_eq!(heard.duration_seconds, Some(2.5));
}

#[tokio::test]
async fn cap_stt_language_hint() {
    let computer = computer();
    let mut hindi = request("whisper-turbo", "namaste");
    hindi.language = Some("HI-in".to_owned());

    computer.hear(hindi.clone()).await.unwrap();

    let asked = computer.asked.lock().unwrap().clone();
    let language = Some("hi".to_owned());
    assert_eq!(asked, [Ask::Hear { language }]);
}

/// The library ends its process over a language Whisper has no sign for, so
/// it is never asked for one. Omnilingual is not told the language.
#[tokio::test]
async fn a_language_whisper_has_no_sign_for_is_refused() {
    let mut klingon = request("whisper-turbo", "nuqneH");
    klingon.language = Some("tlh".to_owned());
    assert_eq!(
        computer().refusal(klingon.clone()).await,
        ErrorKind::UnsupportedLanguage
    );

    klingon.model = "omnilingual-1b".to_owned();
    assert!(computer().hear(klingon).await.is_ok());
}

/// A route goes on to a model that knows Gujarati, which Whisper and Parakeet
/// do not. Parakeet does not know Hindi either.
#[test]
fn gujarati_is_refused_for_whisper_and_parakeet_and_not_for_omnilingual() {
    let mut gujarati = request("", "");
    gujarati.language = Some("gu-IN".to_owned());
    gujarati.audio.format = AudioFormat::Mp3;
    let check = |model: &str| {
        let limits = Limits::from(listed(model));
        check_stt(&limits, &gujarati, &LanguageConfig::default()).map_err(|error| error.kind())
    };
    assert_eq!(check("whisper-turbo"), Err(ErrorKind::UnsupportedLanguage));
    assert_eq!(check("whisper-base"), Err(ErrorKind::UnsupportedLanguage));
    assert_eq!(check("parakeet-v3"), Err(ErrorKind::UnsupportedLanguage));
    assert_eq!(check("omnilingual-1b"), Ok(()));

    let parakeet = &listed("parakeet-v3").languages;
    assert_eq!(parakeet.len(), 25);
    assert!(!parakeet.iter().any(|language| language == "hi"));

    let written = &listed("whisper-turbo").languages;
    assert!(
        WHISPER_LANGUAGES
            .iter()
            .filter(|language| **language != "gu")
            .eq(written)
    );
}

#[tokio::test]
async fn cap_stt_language_detect() {
    let computer = computer();
    let heard = computer.hear(request("whisper-turbo", "good morning"));
    assert_eq!(heard.await.unwrap().language.as_deref(), Some("en"));
}

#[tokio::test]
async fn unsupported_stt_prompt() {
    let mut prompted = request("whisper-turbo", "good morning");
    prompted.prompt = Some("Mausam".to_owned());
    assert_eq!(
        computer().refusal(prompted).await,
        ErrorKind::UnsupportedCapability
    );
}

async fn refuses(detail: SttDetail) {
    let mut timed = request("whisper-turbo", "good morning");
    timed.detail = detail;
    assert_eq!(
        computer().refusal(timed).await,
        ErrorKind::UnsupportedCapability
    );
}

#[tokio::test]
async fn unsupported_stt_word_timestamps() {
    refuses(SttDetail::Words).await;
}

#[tokio::test]
async fn unsupported_stt_verbose() {
    refuses(SttDetail::Segments).await;
}

#[tokio::test]
async fn unsupported_stt_confidence() {
    let computer = computer();
    let heard = computer.hear(request("whisper-turbo", "good morning"));
    assert_eq!(heard.await.unwrap().confidence, None);
}

/// The manifest refuses a WAV file that says it is longer; the process finds
/// the length of the others.
#[tokio::test]
async fn cap_stt_max_clip() {
    for model in MODELS.iter().filter(|model| model.side == Side::Stt) {
        assert_eq!(
            listed(model.name).max_clip_seconds,
            Some(speakmux_local::clip::LONGEST_SECONDS)
        );
    }
    let error = computer().hear(request("whisper-turbo", "long")).await;
    assert_eq!(error.unwrap_err().kind(), ErrorKind::InputTooLarge);
}

#[test]
fn unsupported_stt_live() {
    assert!(!computer().local.hears_live());
}

#[test]
fn unsupported_stt_live_partials() {
    assert!(!computer().local.hears_live());
}

#[tokio::test]
async fn cap_common_error_mapping() {
    let computer = computer();
    for (recording, kind) in [
        ("format", ErrorKind::UnsupportedFormat),
        ("recording", ErrorKind::InvalidRequest),
        ("long", ErrorKind::InputTooLarge),
        ("model", ErrorKind::Upstream),
        ("end", ErrorKind::Upstream),
    ] {
        let error = computer.hear(request("whisper-turbo", recording)).await;
        let error = error.unwrap_err();
        assert_eq!((error.kind(), error.refusal()), (kind, None), "{recording}");
    }
    let next = computer.hear(request("whisper-turbo", "good morning"));
    assert_eq!(next.await.unwrap().text, "good morning");
}

/// A model that is not there, or was changed, is no failure that sets the
/// target aside: it works as soon as it was downloaded.
#[tokio::test]
async fn a_model_that_is_not_on_this_computer_says_so() {
    let computer = computer();
    let changed = computer.folder.path().join("whisper-base").join("model");
    std::fs::write(changed, "longer").unwrap();
    std::fs::remove_dir_all(computer.folder.path().join("omnilingual-1b")).unwrap();

    for model in ["whisper-base", "omnilingual-1b"] {
        let error = computer.hear(request(model, "good morning")).await;
        let error = error.unwrap_err();
        assert_eq!(error.refusal(), Some(Refusal::ModelNotHere), "{model}");
        assert_eq!(error.kind(), ErrorKind::Upstream);
        assert!(!error.is_providers_fault());
        assert!(error.message().contains("speakmux model get"), "{error}");
    }

    put(&computer.speech.shelf, "omnilingual-1b").unwrap();
    let request = request("omnilingual-1b", "good morning");
    assert!(computer.hear(request).await.is_ok());
}

#[tokio::test]
async fn a_name_that_is_no_model_for_speech_to_text_is_refused() {
    for model in ["whisper-huge", "supertonic-3", ""] {
        let kind = computer().refusal(request(model, "good morning")).await;
        assert_eq!(kind, ErrorKind::UnsupportedCapability, "{model}");
    }
}

/// What the registry builds before a gateway puts in what runs the models,
/// which is all there is in a build without the speech library.
#[tokio::test]
async fn without_the_speech_library_every_request_is_refused() {
    let config = load("[providers.local]\n", "c.toml").unwrap();
    let nothing_set = std::collections::BTreeMap::<String, String>::new();
    let providers = registry::targets(&config, &nothing_set)
        .unwrap()
        .providers();
    let bare = providers.provider("local", 0).unwrap().stt.clone().unwrap();
    let asked = request("whisper-turbo", "good morning");
    let error = bare.transcribe(asked.clone()).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::UnsupportedCapability);
    assert!(error.message().contains("built without"), "{error}");

    let computer = computer();
    let running = run_with(providers, &config, &computer.speech);
    let runs = running.provider("local", 0).unwrap().stt.clone().unwrap();
    assert_eq!(runs.transcribe(asked).await.unwrap().text, "good morning");
    assert!(running.provider("local", 0).unwrap().tts.is_some());
}

#[test]
fn unsupported_common_quota_detection() {
    assert!(no_failure_is_of(ErrorKind::Quota));
}

#[test]
fn unsupported_common_multi_credential() {
    assert_eq!(registry::needs_key(LOCAL_KIND), Some(false));
    assert!(no_failure_is_of(ErrorKind::Auth));
}

fn no_failure_is_of(kind: ErrorKind) -> bool {
    [Why::Format, Why::Recording, Why::TooLong, Why::Model]
        .into_iter()
        .map(|why| {
            super::failed(speakmux_local::host::HostError::Failed {
                why,
                message: String::new(),
            })
        })
        .all(|error| error.kind() != kind)
}

/// A setting for a proxy is refused, so nobody thinks that one is used.
#[test]
fn unsupported_common_outbound_proxy() {
    assert!(load("[providers.local]\nproxy = \"direct\"\n", "c.toml").is_err());
}

#[test]
fn unsupported_common_passthrough() {
    assert!(load("[providers.local]\nbase_url = \"http://a\"\n", "c.toml").is_err());
}

#[test]
fn cap_common_cost_estimate() {
    for model in &registry::manifest(LOCAL_KIND).unwrap().models {
        let day = registry::PRICED_ON;
        let chain = match model.kind {
            Kind::Stt => ChainKind::Stt,
            Kind::Tts => ChainKind::Tts,
        };
        let price = registry::price(LOCAL_KIND, chain, &model.id, day).unwrap();
        let cost = registry::cost(price, model.kind, Some(3_600.0), Some(1_000_000));
        assert_eq!(cost, Some(0.0), "{}", model.id);
    }
}

/// The models of the manifest are those that can be downloaded.
#[test]
fn every_model_is_in_the_manifest() {
    let chain = |side| match side {
        Side::Stt => ChainKind::Stt,
        Side::Tts => ChainKind::Tts,
    };
    let offered: Vec<_> = MODELS
        .iter()
        .map(|model| (model.name.to_owned(), chain(model.side)))
        .collect();
    assert_eq!(registry::known_models(LOCAL_KIND), offered);
}
