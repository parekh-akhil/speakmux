//! The process that runs a model: `speakmux` started again with a hidden
//! command. It opens one model, answers one question after the other, and ends
//! when the gateway closes its input.

use std::io::{self, Read, Write};
use std::path::Path;

use crate::clip::{self, ClipError, SAMPLE_RATE};
use crate::engine::{EngineError, Recognizer, RecognizerFiles};
use crate::wire::{Answer, Ask, Why, read, write};

/// Answers what comes from `from` on `to` until `from` ends.
///
/// # Errors
///
/// What goes wrong with `from` or `to`; a question that cannot be answered is
/// an answer.
pub fn run(mut from: impl Read, mut to: impl Write) -> io::Result<()> {
    let mut model = None;
    while let Some((ask, body)) = read::<Ask>(&mut from)? {
        let answer = match ask {
            Ask::Open {
                model: name,
                folder,
                threads,
            } => match open(&name, &folder, threads) {
                Ok(opened) => {
                    model = Some(opened);
                    Answer::Open
                }
                Err(error) => failed(Why::Model, &error),
            },
            Ask::Hear { language } => match &model {
                Some(model) => hear(model, body, language.as_deref()),
                None => failed(Why::Model, &"no model is open"),
            },
        };
        write(&mut to, &answer, &[])?;
    }
    Ok(())
}

/// Opens the model `name`, whose files are in `folder`.
fn open(name: &str, folder: &Path, threads: u16) -> Result<Recognizer, EngineError> {
    let file = |name: &str| folder.join(name);
    let files = if name.starts_with("whisper-") {
        RecognizerFiles::Whisper {
            encoder: file("encoder.onnx"),
            decoder: file("decoder.onnx"),
            tokens: file("tokens.txt"),
        }
    } else {
        RecognizerFiles::Omnilingual {
            model: file("model.onnx"),
            tokens: file("tokens.txt"),
        }
    };
    Recognizer::open(&files, threads)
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
