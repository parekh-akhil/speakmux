//! The process that runs a model: `speakmux` started again with a hidden
//! command. It opens one model, answers one question after the other, and ends
//! when the gateway closes its input.

use std::io::{self, Read, Write};
use std::path::Path;

use crate::clip::{self, ClipError, SAMPLE_RATE};
use crate::engine::{
    EngineError, Recognizer, RecognizerFiles, Spoken, Synthesizer, SynthesizerFiles,
};
use crate::pace;
use crate::paradee::{Paradee, ParadeeFiles};
use crate::wire::{Answer, Ask, Line, Why, read, write};

/// An open model.
enum Model {
    Hears(Recognizer),
    Speaks(Synthesizer),
    /// Speaks too, each voice in its one language.
    Paradee(Box<Paradee>),
}

/// Answers what comes from `from` on `to` until `from` ends.
///
/// # Errors
///
/// What goes wrong with `from` or `to`; a question that cannot be answered is
/// an answer.
pub fn run(mut from: impl Read, mut to: impl Write) -> io::Result<()> {
    let mut model = None;
    while let Some((ask, body)) = read::<Ask>(&mut from)? {
        let mut sound = Vec::new();
        let answer = match (ask, &model) {
            (
                Ask::Open {
                    model: name,
                    folder,
                    threads,
                },
                _,
            ) => match open(&name, &folder, threads) {
                Ok(opened) => {
                    model = Some(opened);
                    Answer::Open
                }
                Err(error) => failed(Why::Model, &error),
            },
            (Ask::Hear { language }, Some(Model::Hears(model))) => {
                hear(model, body, language.as_deref())
            }
            (Ask::Speak(line), Some(Model::Speaks(model))) => {
                speak(&line, &mut sound, |text, speed| {
                    model.speak(text, line.voice, &line.language, speed)
                })
            }
            (Ask::Speak(line), Some(Model::Paradee(model))) => {
                speak(&line, &mut sound, |text, speed| {
                    model.speak(text, line.voice, speed)
                })
            }
            _ => failed(Why::Model, &"no model is open that can do that"),
        };
        write(&mut to, &answer, &sound)?;
    }
    Ok(())
}

/// Opens the model `name`, whose files are in `folder`.
fn open(name: &str, folder: &Path, threads: u16) -> Result<Model, EngineError> {
    let file = |name: &str| folder.join(name);
    if name.starts_with("supertonic-") {
        let files = SynthesizerFiles {
            duration_predictor: file("duration_predictor.onnx"),
            text_encoder: file("text_encoder.onnx"),
            vector_estimator: file("vector_estimator.onnx"),
            vocoder: file("vocoder.onnx"),
            settings: file("tts.json"),
            characters: file("unicode_indexer.bin"),
            voices: file("voice.bin"),
        };
        return Synthesizer::open(&files, threads).map(Model::Speaks);
    }
    if name.starts_with("paradee-") {
        let files = ParadeeFiles {
            model: file("model.onnx"),
            sounds: file("g2p.onnx"),
            words: file("g2p.json.gz"),
        };
        return Paradee::open(&files, threads).map(|model| Model::Paradee(Box::new(model)));
    }
    let files = if name.starts_with("whisper-") {
        RecognizerFiles::Whisper {
            encoder: file("encoder.onnx"),
            decoder: file("decoder.onnx"),
            tokens: file("tokens.txt"),
        }
    } else if name.starts_with("parakeet-") {
        RecognizerFiles::Parakeet {
            encoder: file("encoder.onnx"),
            decoder: file("decoder.onnx"),
            joiner: file("joiner.onnx"),
            tokens: file("tokens.txt"),
        }
    } else {
        RecognizerFiles::Omnilingual {
            model: file("model.onnx"),
            tokens: file("tokens.txt"),
        }
    };
    Recognizer::open(&files, threads).map(Model::Hears)
}

/// Speaks `line` into `sound` with `model`, which is given a text and a speed.
fn speak(
    line: &Line,
    sound: &mut Vec<u8>,
    model: impl FnOnce(&str, f32) -> Result<Spoken, EngineError>,
) -> Answer {
    // The library cannot take a NUL, which nobody would hear.
    let text = line.text.replace('\0', " ");
    // The model speaks slowly well, and leaves out words when it hurries.
    let slowly = line.speed.min(1.0);
    match model(&text, slowly) {
        Ok(spoken) => {
            let rate = spoken.sample_rate;
            let heard = clip::without_silent_ends(&spoken.samples, rate);
            *sound = clip::pcm(&pace::faster(heard, rate, line.speed));
            Answer::Spoken { sample_rate: rate }
        }
        Err(error) => failed(Why::Model, &error),
    }
}

/// Writes down `recording`, piece by piece when it is long. Without a
/// `language` the model finds that of each piece, because people change it in
/// the middle of a recording; the answer names that of the first.
fn hear(model: &Recognizer, recording: Vec<u8>, language: Option<&str>) -> Answer {
    let samples = match clip::read(recording, clip::LONGEST_SECONDS) {
        Ok(samples) => samples,
        Err(error) => {
            let why = match error {
                ClipError::Format => Why::Format,
                ClipError::Damaged => Why::Recording,
                ClipError::TooLong => Why::TooLong,
            };
            return failed(why, &error);
        }
    };
    let longest = model.longest_seconds() as usize * SAMPLE_RATE as usize;
    let mut found = language.map(str::to_owned);
    let mut texts = Vec::new();
    for piece in clip::pieces(&samples, longest) {
        match model.transcribe(&samples[piece], language) {
            Ok(heard) => {
                found = found.or(heard.language);
                texts.push(heard.text);
            }
            Err(error) => return failed(Why::Model, &error),
        }
    }
    texts.retain(|text| !text.is_empty());
    Answer::Heard {
        text: texts.join(" "),
        language: found,
        seconds: samples.len() as f64 / f64::from(SAMPLE_RATE),
    }
}

fn failed(why: Why, message: &impl ToString) -> Answer {
    Answer::Failed {
        why,
        message: message.to_string(),
    }
}
