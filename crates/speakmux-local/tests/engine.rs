//! Opening models: what a missing and a damaged file give, on every system.
//! No model is needed, so these run in CI. Running real models is in
//! `live.rs`.
#![cfg(feature = "engine")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};

use speakmux_local::engine::{
    EngineError, Recognizer, RecognizerFiles, Synthesizer, SynthesizerFiles,
};
use tempfile::TempDir;

/// Writes a list of tokens the library can read. With a damaged one it ends
/// the program, tests included.
fn tokens(folder: &Path) -> PathBuf {
    let path = folder.join("tokens.txt");
    fs::write(&path, "a 0\nb 1\n").unwrap();
    path
}

/// Writes a file that no library can read as a model.
fn damaged(folder: &Path, name: &str) -> PathBuf {
    let path = folder.join(name);
    fs::write(&path, "this is no model").unwrap();
    path
}

fn whisper(folder: &Path) -> RecognizerFiles {
    RecognizerFiles::Whisper {
        encoder: damaged(folder, "encoder.onnx"),
        decoder: damaged(folder, "decoder.onnx"),
        tokens: tokens(folder),
    }
}

fn omnilingual(folder: &Path) -> RecognizerFiles {
    RecognizerFiles::Omnilingual {
        model: damaged(folder, "model.onnx"),
        tokens: tokens(folder),
    }
}

fn parakeet(folder: &Path) -> RecognizerFiles {
    RecognizerFiles::Parakeet {
        encoder: damaged(folder, "encoder.onnx"),
        decoder: damaged(folder, "decoder.onnx"),
        joiner: damaged(folder, "joiner.onnx"),
        tokens: tokens(folder),
    }
}

fn supertonic(folder: &Path) -> SynthesizerFiles {
    SynthesizerFiles {
        duration_predictor: damaged(folder, "duration.onnx"),
        text_encoder: damaged(folder, "text.onnx"),
        vector_estimator: damaged(folder, "vector.onnx"),
        vocoder: damaged(folder, "vocoder.onnx"),
        settings: damaged(folder, "tts.json"),
        characters: damaged(folder, "characters.bin"),
        voices: damaged(folder, "voices.bin"),
    }
}

#[test]
fn the_library_in_the_build_is_the_version_the_workspace_names() {
    let library = speakmux_local::library().expect("the feature links the library");

    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    let named = format!("sherpa-onnx = \"={}\"", library.sherpa_onnx);
    assert!(
        fs::read_to_string(manifest).unwrap().contains(&named),
        "{named}"
    );
    assert!(!library.onnx_runtime.is_empty());
}

#[test]
fn a_damaged_speech_to_text_model_is_an_error() {
    let folder = TempDir::new().unwrap();

    for files in [
        whisper(folder.path()),
        omnilingual(folder.path()),
        parakeet(folder.path()),
    ] {
        assert_eq!(
            Recognizer::open(&files, 1).err(),
            Some(EngineError::NotOpened)
        );
    }
}

#[test]
fn a_missing_file_is_named() {
    let folder = TempDir::new().unwrap();
    let files = omnilingual(folder.path());
    let missing = folder.path().join("model.onnx");
    fs::remove_file(&missing).unwrap();

    let opened = Recognizer::open(&files, 1);

    assert_eq!(opened.err(), Some(EngineError::FileMissing(missing)));
}

#[test]
fn a_missing_file_of_a_voice_model_is_named() {
    let folder = TempDir::new().unwrap();
    let files = supertonic(folder.path());
    let missing = folder.path().join("voices.bin");
    fs::remove_file(&missing).unwrap();

    let opened = Synthesizer::open(&files, 1);

    assert_eq!(opened.err(), Some(EngineError::FileMissing(missing)));
}
