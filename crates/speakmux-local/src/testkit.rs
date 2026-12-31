//! What stands in for the models in the tests of the crates that use this one.

use std::io;

use tokio::io::duplex;

use crate::host::{Process, Start};
use crate::models::{MODELS, Model, ModelFile};
use crate::shelf::Shelf;
use crate::wire::{Answer, Ask, receive, send};

/// Every model speakmux offers, with one small file each.
pub const SMALL_MODELS: &[Model] = &ALL_SMALL;

const ALL_SMALL: [Model; MODELS.len()] = {
    let mut all = [small(0); MODELS.len()];
    let mut place = 1;
    while place < all.len() {
        all[place] = small(place);
        place += 1;
    }
    all
};

const fn small(place: usize) -> Model {
    Model {
        files: &[ModelFile {
            packed: "model",
            name: "model",
            bytes: 1,
        }],
        ..MODELS[place]
    }
}

/// Puts the files of `model`, one of [`SMALL_MODELS`], on `shelf`.
///
/// # Errors
///
/// What the system says.
pub fn put(shelf: &Shelf, model: &str) -> io::Result<()> {
    let found = SMALL_MODELS
        .iter()
        .find(|small| small.name == model)
        .ok_or(io::ErrorKind::NotFound)?;
    let place = shelf.place(found);
    std::fs::create_dir_all(&place)?;
    std::fs::write(place.join("model"), "m")
}

/// In place of the process of a model, a task that gives the answers of a
/// function, for the questions after [`Ask::Open`]. An answer of `None` ends
/// it, as a damaged model ends its process. What it speaks has one sample for
/// each byte of the text, so that a test can read it.
#[derive(Debug, Clone)]
pub struct StandIn<F>(pub F);

impl<F> Start for StandIn<F>
where
    F: Fn(&Ask, &[u8]) -> Option<Answer> + Clone + Send + Sync + 'static,
{
    fn start(&self) -> io::Result<Process> {
        let (ours, mut theirs) = duplex(1 << 16);
        let answers = self.0.clone();
        tokio::spawn(async move {
            while let Ok((ask, body)) = receive::<Ask>(&mut theirs).await {
                let answer = match &ask {
                    Ask::Open { .. } => Some(Answer::Open),
                    Ask::Hear { .. } | Ask::Speak(_) => answers(&ask, &body),
                };
                let Some(answer) = answer else { return };
                let sound = match (&ask, &answer) {
                    (Ask::Speak(line), Answer::Spoken { .. }) => {
                        line.text.bytes().flat_map(|byte| [byte, 0]).collect()
                    }
                    _ => Vec::new(),
                };
                if send(&mut theirs, &answer, &sound).await.is_err() {
                    return;
                }
            }
        });
        let (from, to) = tokio::io::split(ours);
        Ok(Process {
            to: Box::new(to),
            from: Box::new(from),
            child: None,
        })
    }
}
