//! Real models in processes of the real program, on the maintainer's clips.
//! Ignored, because the models are hundreds of megabytes.
//! `SPEAKMUX_LOCAL_MODELS` names the folder `speakmux model get` downloads to:
//!
//! ```sh
//! cargo test -p speakmux --features local-speech --release --test local_speech -- --ignored --nocapture
//! ```
#![cfg(feature = "local-speech")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use speakmux_local::host::{Heard, Host, HostError, Program, Wanted};
use speakmux_local::wire::Why;

fn host() -> Host {
    Host::new(Program {
        path: PathBuf::from(env!("CARGO_BIN_EXE_speakmux")),
        args: vec!["local-worker".into()],
    })
}

fn wanted(model: &str) -> Wanted {
    let models = std::env::var_os("SPEAKMUX_LOCAL_MODELS")
        .expect("SPEAKMUX_LOCAL_MODELS names the folder of the models");
    Wanted {
        model: model.to_owned(),
        folder: Path::new(&models).join(model),
        threads: 4,
    }
}

fn clip(name: &str) -> Vec<u8> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/audio");
    std::fs::read(folder.join(name)).unwrap()
}

async fn hear(host: &Host, model: &str, language: Option<&str>, name: &str) -> Heard {
    let began = Instant::now();
    let keep = Duration::from_secs(60);
    let heard = host
        .hear(&wanted(model), keep, language, clip(name).into())
        .await
        .unwrap();
    println!(
        "{model} {name}: {:.1} s of audio in {:.1} s, {:?}: {}",
        heard.seconds,
        began.elapsed().as_secs_f64(),
        heard.language,
        heard.text
    );
    heard
}

#[tokio::test]
#[ignore = "needs the models"]
async fn live_the_program_writes_down_speech() {
    let host = host();
    let english = hear(&host, "whisper-turbo", None, "en-names.wav").await;
    assert_eq!(english.language.as_deref(), Some("en"));
    let long = hear(&host, "whisper-turbo", None, "en-long.wav").await;
    assert!(long.text.len() > 100);
    let hindi = hear(&host, "omnilingual-1b", None, "hi-weather.wav").await;
    assert!(hindi.text.contains("मौसम"));
    let gujarati = hear(&host, "omnilingual-1b", None, "gu-weather.wav").await;
    assert!(gujarati.text.contains("હવામાન"));
}

/// A recording that is none, and files that end the library's process: only
/// the one request fails.
#[tokio::test]
#[ignore = "needs the models"]
async fn live_what_cannot_be_read_fails_one_request() {
    let host = host();
    let keep = Duration::from_secs(60);
    let turbo = wanted("whisper-turbo");
    let error = host
        .hear(&turbo, keep, None, "no recording".into())
        .await
        .unwrap_err();
    assert!(
        matches!(
            &error,
            HostError::Failed {
                why: Why::Format,
                ..
            }
        ),
        "{error:?}"
    );
    let broken = tempfile::tempdir().unwrap();
    for name in ["encoder.onnx", "decoder.onnx"] {
        std::fs::copy(turbo.folder.join(name), broken.path().join(name)).unwrap();
    }
    std::fs::write(broken.path().join("tokens.txt"), "no tokens at all").unwrap();
    let damaged = Wanted {
        folder: broken.path().to_owned(),
        ..turbo
    };
    let error = host
        .hear(&damaged, keep, None, clip("en-names.wav").into())
        .await
        .unwrap_err();
    println!("a damaged model: {error}");
    hear(&host, "whisper-turbo", None, "en-names.wav").await;
}
