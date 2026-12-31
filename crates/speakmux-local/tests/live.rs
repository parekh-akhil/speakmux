//! Running the real models on the maintainer's clips. Ignored, because the
//! models are hundreds of megabytes. `SPEAKMUX_LOCAL_MODELS` names the folder
//! that `speakmux model get` downloads to:
//!
//! ```sh
//! cargo test -p speakmux-local --features engine --release --test live -- --ignored --test-threads=1
//! ```
#![cfg(feature = "engine")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use speakmux_local::engine::{
    EngineError, Recognizer, RecognizerFiles, SAMPLE_RATE, Synthesizer, SynthesizerFiles,
};

fn model(name: &str) -> PathBuf {
    let models = std::env::var_os("SPEAKMUX_LOCAL_MODELS")
        .expect("SPEAKMUX_LOCAL_MODELS names the folder of the models");
    Path::new(&models).join(name)
}

fn whisper_turbo() -> Recognizer {
    let folder = model("whisper-turbo");
    let files = RecognizerFiles::Whisper {
        encoder: folder.join("encoder.onnx"),
        decoder: folder.join("decoder.onnx"),
        tokens: folder.join("tokens.txt"),
    };
    Recognizer::open(&files, 4).unwrap()
}

fn omnilingual() -> Recognizer {
    let folder = model("omnilingual-1b");
    let files = RecognizerFiles::Omnilingual {
        model: folder.join("model.onnx"),
        tokens: folder.join("tokens.txt"),
    };
    Recognizer::open(&files, 4).unwrap()
}

fn parakeet() -> Recognizer {
    let folder = model("parakeet-v3");
    let files = RecognizerFiles::Parakeet {
        encoder: folder.join("encoder.onnx"),
        decoder: folder.join("decoder.onnx"),
        joiner: folder.join("joiner.onnx"),
        tokens: folder.join("tokens.txt"),
    };
    Recognizer::open(&files, 4).unwrap()
}

fn supertonic() -> Synthesizer {
    let folder = model("supertonic-3");
    let files = SynthesizerFiles {
        duration_predictor: folder.join("duration_predictor.onnx"),
        text_encoder: folder.join("text_encoder.onnx"),
        vector_estimator: folder.join("vector_estimator.onnx"),
        vocoder: folder.join("vocoder.onnx"),
        settings: folder.join("tts.json"),
        characters: folder.join("unicode_indexer.bin"),
        voices: folder.join("voice.bin"),
    };
    Synthesizer::open(&files, 4).unwrap()
}

/// The samples of a clip of `testdata/audio`: 16-bit PCM, after the length
/// that follows the word `data`.
fn clip(name: &str) -> Vec<f32> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../testdata/audio/{name}.wav"));
    let file = std::fs::read(path).unwrap();
    let data = file.windows(4).position(|word| word == b"data").unwrap() + 8;
    file[data..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| f32::from(i16::from_le_bytes(*pair)) / 32768.0)
        .collect()
}

#[test]
#[ignore = "runs a real model"]
fn live_whisper_writes_english_and_hindi_to_the_end() {
    let whisper = whisper_turbo();

    let english = whisper.transcribe(&clip("en-names"), Some("en")).unwrap();
    let hindi = whisper.transcribe(&clip("hi-mixed"), Some("hi")).unwrap();
    let found = whisper.transcribe(&clip("hi-weather"), None).unwrap();

    assert!(
        english.text.contains("Priya Deshmukh in Ahmedabad"),
        "{}",
        english.text
    );
    // The end of the sentence, which the library's own limit cuts off.
    assert!(hindi.text.contains("रहा"), "{}", hindi.text);
    assert_eq!(found.language.as_deref(), Some("hi"));
}

#[test]
#[ignore = "runs a real model"]
fn live_a_whisper_model_that_repeats_itself_is_an_error() {
    let heard = whisper_turbo().transcribe(&clip("gu-weather"), Some("gu"));

    assert_eq!(heard.err(), Some(EngineError::RepeatedItself));
}

#[test]
#[ignore = "runs a real model"]
fn live_whisper_takes_a_clip_of_a_moment_and_refuses_a_long_one() {
    let whisper = whisper_turbo();

    whisper
        .transcribe(&clip("en-weather")[..1600], Some("en"))
        .unwrap();
    let long = vec![0.0; 31 * SAMPLE_RATE as usize];

    assert_eq!(
        whisper.transcribe(&long, None).err(),
        Some(EngineError::ClipTooLong(30))
    );
}

#[test]
#[ignore = "runs a real model"]
fn live_omnilingual_writes_hindi_and_gujarati() {
    let omnilingual = omnilingual();

    let hindi = omnilingual.transcribe(&clip("hi-weather"), None).unwrap();
    let gujarati = omnilingual.transcribe(&clip("gu-weather"), None).unwrap();

    assert_eq!(hindi.text, "आज मुंबई में मौसम कैसा है");
    assert!(gujarati.text.ends_with("હવામાન કેવું છે"), "{}", gujarati.text);
}

#[test]
#[ignore = "runs a real model"]
fn live_parakeet_writes_english_takes_a_moment_and_refuses_a_long_clip() {
    let parakeet = parakeet();

    let english = parakeet.transcribe(&clip("en-numbers"), None).unwrap();
    parakeet
        .transcribe(&clip("en-weather")[..1600], None)
        .unwrap();
    let long = vec![0.0; 21 * SAMPLE_RATE as usize];

    assert!(english.text.contains("twenty-five"), "{}", english.text);
    assert_eq!(english.language, None);
    assert_eq!(
        parakeet.transcribe(&long, None).err(),
        Some(EngineError::ClipTooLong(20))
    );
}

#[test]
#[ignore = "runs a real model"]
fn live_supertonic_speaks_hindi_that_whisper_can_read() {
    let supertonic = supertonic();

    let spoken = supertonic
        .speak("आज मुंबई में मौसम कैसा है?", 0, "hi", 1.0)
        .unwrap();
    let step = f64::from(spoken.sample_rate) / f64::from(SAMPLE_RATE);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let heard: Vec<f32> = (0..)
        .map(|index| (f64::from(index) * step) as usize)
        .map_while(|index| spoken.samples.get(index).copied())
        .collect();
    let heard = whisper_turbo().transcribe(&heard, Some("hi")).unwrap();

    assert_eq!(supertonic.voices(), 10);
    assert!(heard.text.contains("मुंबई में मौसम"), "{}", heard.text);
    assert_eq!(
        supertonic.speak("hello", 10, "en", 1.0).err(),
        Some(EngineError::NoSuchVoice(10))
    );
    assert_eq!(
        supertonic.speak("a\0b", 0, "en", 1.0).err(),
        Some(EngineError::NulInText)
    );
}
