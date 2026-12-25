//! Live tests: real models, in processes of the real program, through the
//! adapter.
//!
//! They are ignored by default, because the models are hundreds of megabytes.
//! `SPEAKMUX_PROGRAM` names a speakmux built with `--features local-speech`,
//! and `SPEAKMUX_LOCAL_MODELS` the folder `speakmux model get` downloads to:
//!
//! ```sh
//! cargo test -p speakmux-providers --lib local::live -- --ignored --test-threads=1
//! ```
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::Path;

use bytes::Bytes;
use speakmux_core::config::LocalConfig;
use speakmux_core::speech::{
    AudioFormat, AudioInput, ErrorKind, SttDetail, SttProvider, SttRequest,
};
use speakmux_local::host::{Host, Program};
use speakmux_local::models::MODELS;
use speakmux_local::shelf::Shelf;

use super::{Local, Speech};

fn path(variable: &str) -> OsString {
    env::var_os(variable).unwrap_or_else(|| panic!("{variable} is not set; see the module"))
}

fn local() -> Local {
    let speech = Speech {
        host: Host::new(Program {
            path: path("SPEAKMUX_PROGRAM").into(),
            args: vec!["local-worker".into()],
        }),
        models: MODELS,
        shelf: Shelf::new(path("SPEAKMUX_LOCAL_MODELS").into()),
    };
    Local::new(speech, &LocalConfig::default())
}

fn request(model: &str, language: Option<&str>, clip: &str) -> SttRequest {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/audio");
    SttRequest {
        model: model.to_owned(),
        audio: AudioInput {
            bytes: Bytes::from(fs::read(folder.join(clip)).unwrap()),
            format: AudioFormat::Wav,
        },
        language: language.map(str::to_owned),
        prompt: None,
        detail: SttDetail::Text,
    }
}

#[tokio::test]
#[ignore = "needs the models and the program"]
async fn live_whisper_hears_english_and_hindi() {
    let local = local();
    let english = request("whisper-turbo", None, "en-weather.wav");
    let heard = local.transcribe(english).await.unwrap();
    println!("{heard:?}");
    assert_eq!(heard.language.as_deref(), Some("en"));
    assert!(heard.text.to_lowercase().contains("weather"));

    let hindi = request("whisper-turbo", Some("hi-IN"), "hi-weather.wav");
    let heard = local.transcribe(hindi).await.unwrap();
    println!("{heard:?}");
    // Not the whole sentence: it gets a word of it wrong.
    assert!(heard.text.contains("कैसा है"));
}

#[tokio::test]
#[ignore = "needs the models and the program"]
async fn live_omnilingual_hears_gujarati() {
    let gujarati = request("omnilingual-1b", Some("gu"), "gu-weather.wav");
    let heard = local().transcribe(gujarati).await.unwrap();
    println!("{heard:?}");
    assert!(heard.text.contains("હવામાન"));
}

#[tokio::test]
#[ignore = "needs the models and the program"]
async fn live_what_is_no_recording_is_an_unsupported_format() {
    let mut nothing = request("whisper-turbo", None, "en-weather.wav");
    nothing.audio.bytes = Bytes::from_static(b"no recording");
    let error = local().transcribe(nothing).await.unwrap_err();
    assert_eq!(error.kind(), ErrorKind::UnsupportedFormat);
}
