//! What hears the person: a task that is given their audio and says what it
//! heard.
//!
//! A model with live transcription hears the words while they are said. For
//! any other model, such as one on this computer, the gateway finds the
//! pauses itself ([`pauses`](super::pauses)) and transcribes each phrase as a
//! clip once it is over.

use bytes::Bytes;
use futures_util::StreamExt;
use futures_util::stream::FuturesOrdered;
use speakmux_core::config::ChainKind;
use speakmux_core::routing::language::Request;
use speakmux_core::routing::live::{Hearing, Said};
use speakmux_core::routing::time::RandomJitter;
use speakmux_core::routing::trace::{Attempt, ChainError};
use speakmux_core::speech::{
    AudioFormat, AudioInput, LiveEvent, LiveRequest, ProviderError, SttDetail, SttRequest, Turns,
};
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until};

use super::super::session::of_stays;
use super::super::sides::{End, First, KEEP_OPEN, Step, both, pass};
use super::Task;
use super::parts::{Part, Parts};
use super::pauses::{Found, Pauses};
use super::sound;
use crate::error::{ApiError, Code};
use crate::routed::Route;

/// How many steps of the client may wait: 25 seconds of audio in pieces of
/// 100 ms, while a provider opens its session.
const WAITING: usize = 256;

/// The code of a target that has no live transcription.
const NOT_LIVE: &str = "unsupported_capability";

const FULL: &str = "a phrase may have at most 120 seconds; what comes after them is left out";
const NOT_HEARD: &str = "a phrase of the person could not be transcribed";

/// Who is to hear, and how.
#[derive(Debug, Clone)]
pub(super) struct Hears {
    /// The chain of speech to text, or `provider/model`.
    pub(super) model: String,
    pub(super) language: Option<String>,
    /// The rate of the audio, in Hz.
    pub(super) rate: u32,
    /// The silence that ends a phrase; `None` leaves that to the client.
    pub(super) silence_ms: Option<u32>,
}

/// What was heard.
pub(super) enum Heard {
    /// Someone began to speak, this many milliseconds after the first audio.
    Began(u64),
    /// Sound that may be speech, at this time in milliseconds. Words tell.
    Sound(u64),
    /// The words so far, which may still change.
    Partial(String),
    /// More words, which will not change.
    Settled(String),
    /// Someone stopped speaking at this time. The words are still to come.
    Paused(u64),
    /// All words of a phrase, which may be none. `awaited` when it answers a
    /// commit of the client or a [`Paused`](Self::Paused).
    Phrase { text: String, awaited: bool },
    /// The awaited words of a phrase will not come.
    Missed(ApiError),
    /// Something the client should know. Nothing ends.
    Note(ApiError),
    /// Nothing more will be heard.
    Broke(ApiError),
}

/// The task that hears, from outside. Dropping `steps` ends it, after its
/// last words.
pub(super) struct Ears {
    pub(super) steps: mpsc::Sender<Step>,
    pub(super) heard: mpsc::UnboundedReceiver<Heard>,
    pub(super) task: Task,
}

impl Ears {
    pub(super) fn open(parts: Parts, hears: Hears) -> Self {
        let (steps, given) = mpsc::channel(WAITING);
        // What is heard is far less than the audio, which is bounded.
        let (sender, heard) = mpsc::unbounded_channel();
        let task = Task(tokio::spawn(listen(parts, hears, given, sender)));
        Self { steps, heard, task }
    }
}

type Tell = mpsc::UnboundedSender<Heard>;

/// Says `heard`. When the session is over nobody hears it.
fn tell(sender: &Tell, heard: Heard) {
    let _ = sender.send(heard);
}

async fn listen(parts: Parts, hears: Hears, steps: mpsc::Receiver<Step>, sender: Tell) {
    let sent = hears.language.as_deref();
    let route = match Route::find(&parts.state, &hears.model, sent, Request::Transcription) {
        Ok(route) => route,
        Err(answer) => {
            let code = answer.extensions().get::<Code>().copied();
            let error = ApiError::of(code.unwrap_or(Code::ChainExhausted));
            return tell(&sender, Heard::Broke(error));
        }
    };
    let request = LiveRequest {
        model: hears.model.clone(),
        language: route.language().map(|language| language.code.to_owned()),
        prompt: None,
        sample_rate: hears.rate,
        turns: match hears.silence_ms {
            None => Turns::Committed,
            silence_ms => Turns::Detected {
                silence_ms,
                optional: false,
            },
        },
    };
    let mut part = parts.begin(&route, ChainKind::Stt);
    part.line.live = true;
    part.line.status = axum::http::StatusCode::SWITCHING_PROTOCOLS;
    if let Some(facts) = part.facts() {
        facts.live = true;
    }
    match route.chain().live(request, &RandomJitter).await {
        Ok(routed) => {
            let (hearing, said) = routed.value;
            live(part, steps, hearing, said, &sender).await;
        }
        Err(error) if is_not_live(&error) => {
            part.forget();
            clips(&parts, &hears, &route, steps, &sender).await;
        }
        Err(error) => {
            part.failed(&error);
            tell(&sender, Heard::Broke(ApiError::of_chain(&error)));
        }
    }
}

/// Whether a target only takes finished clips, so that they are worth a try.
fn is_not_live(error: &ChainError) -> bool {
    let not_live = |attempt: &Attempt| attempt.outcome == Err(NOT_LIVE);
    error.attempts().iter().any(not_live)
}

/// Hears through a live transcription until its end.
async fn live(
    mut part: Part,
    mut steps: mpsc::Receiver<Step>,
    mut hearing: Hearing,
    mut said: Said<'_>,
    sender: &Tell,
) {
    let first = First::default();
    let listening = async {
        let mut kept = Instant::now();
        loop {
            tokio::select! {
                step = steps.recv() => {
                    let Some(step) = step else { break };
                    first.note(&step);
                    kept = Instant::now();
                    pass(step, &mut hearing).await?;
                }
                () = sleep_until(kept + KEEP_OPEN) => {
                    kept = Instant::now();
                    hearing.keep_open().await?;
                }
            }
        }
        hearing.finish().await?;
        Ok(End::Closed)
    };
    let telling = async {
        while let Some(event) = said.next().await? {
            let heard = said_live(event);
            if matches!(&heard, Heard::Partial(text) | Heard::Settled(text) if !text.is_empty()) {
                first.word();
            }
            tell(sender, heard);
        }
        Ok::<_, ProviderError>(())
    };
    let end = both(listening, telling).await;
    let facts = part.line.facts.take();
    if let Some((attempts, earlier, facts)) = facts.and_then(|facts| of_stays(said.stays(), &facts))
    {
        part.tried(&attempts);
        part.line.earlier = earlier;
        part.line.facts = Some(facts);
    }
    part.line.first_ms = first.took();
    if let End::Broke(error) = end {
        part.broke();
        tell(sender, Heard::Broke(error));
    } else {
        part.done();
    }
}

fn said_live(event: LiveEvent) -> Heard {
    match event {
        LiveEvent::SpeechStarted { at } => Heard::Sound(super::super::voice::millis(at)),
        LiveEvent::Partial { text } => Heard::Partial(text),
        LiveEvent::Settled { text } => Heard::Settled(text),
        LiveEvent::Phrase(phrase) => Heard::Phrase {
            text: phrase.text,
            awaited: phrase.committed,
        },
    }
}

/// Hears phrase by phrase, each as a clip.
async fn clips(
    parts: &Parts,
    hears: &Hears,
    route: &Route<'_>,
    mut steps: mpsc::Receiver<Step>,
    sender: &Tell,
) {
    let mut pauses = Pauses::new(hears.rate, hears.silence_ms);
    let mut clips = FuturesOrdered::new();
    let mut open = true;
    loop {
        tokio::select! {
            Some(heard) = clips.next(), if !clips.is_empty() => tell(sender, heard),
            step = steps.recv(), if open => match step {
                Some(Step::Audio(audio)) => for found in pauses.push(&audio) {
                    match found {
                        Found::Began(at) => tell(sender, Heard::Began(at)),
                        Found::Ended(said, at) => {
                            tell(sender, Heard::Paused(at));
                            clips.push_back(clip(parts, hears, route, said));
                        }
                        Found::Full => {
                            let error = ApiError::new(Code::InputTooLarge, FULL);
                            tell(sender, Heard::Note(error));
                        }
                    }
                },
                Some(Step::Commit) => {
                    clips.push_back(clip(parts, hears, route, pauses.commit()));
                }
                None => open = false,
            },
            else => break,
        }
    }
}

/// Transcribes `said`, one phrase.
async fn clip(parts: &Parts, hears: &Hears, route: &Route<'_>, said: Bytes) -> Heard {
    if said.is_empty() {
        return Heard::Phrase {
            text: String::new(),
            awaited: true,
        };
    }
    let mut part = parts.begin(route, ChainKind::Stt);
    let length = sound::millis(said.len() as u64, hears.rate);
    if let Some(facts) = part.facts() {
        // A length of at most two minutes fits.
        facts.audio_seconds = Some(length as f64 / 1_000.0);
    }
    let request = SttRequest {
        model: hears.model.clone(),
        audio: AudioInput {
            bytes: sound::wav(&said, hears.rate),
            format: AudioFormat::Wav,
        },
        language: route.language().map(|language| language.code.to_owned()),
        prompt: None,
        detail: SttDetail::Text,
    };
    drop(said);
    match route.chain().transcribe(request, &RandomJitter).await {
        Ok(routed) => {
            part.tried(&routed.attempts);
            part.done();
            if let Some(facts) = part.facts() {
                facts.tokens = routed.value.tokens;
                facts.provider_requests = routed.value.provider_requests;
            }
            Heard::Phrase {
                text: routed.value.text.trim().to_owned(),
                awaited: true,
            }
        }
        Err(error) => {
            part.failed(&error);
            Heard::Missed(ApiError::new(Code::of_chain(&error), NOT_HEARD))
        }
    }
}

#[cfg(test)]
mod tests {
    use speakmux_core::speech::ErrorKind;

    use super::*;

    #[test]
    fn the_code_of_a_model_without_live_transcription_is_known() {
        let error = ProviderError::new(ErrorKind::UnsupportedCapability, "x");
        assert_eq!(error.code(), NOT_LIVE);
    }
}
