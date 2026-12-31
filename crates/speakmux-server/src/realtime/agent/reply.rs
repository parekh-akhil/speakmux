//! One answer of the agent: a task that asks the language model and speaks
//! what it writes, sentence by sentence, while it writes it. Dropping the
//! [`Reply`] ends both at once.

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use speakmux_core::config::ChainKind;
use speakmux_core::routing::language::Request;
use speakmux_core::routing::time::RandomJitter;
use speakmux_core::speech::{AudioFormat, ErrorKind, TtsRequest};
use speakmux_providers::chat::{ChatModel, Message};
use tokio::sync::mpsc;
use tokio::time::timeout;

use super::Task;
use super::parts::Parts;
use super::sentences::Sentences;
use super::sound::{RATE, Sound};
use crate::error::{ApiError, Code};
use crate::routed::Route;

/// How many sentences may wait to be spoken, and how many pieces of audio to
/// be sent.
const WAITING: usize = 8;

/// The most audio in one event: 200 ms.
const PIECE: usize = RATE as usize / 5 * 2;

/// The longest the language model may write nothing.
const SILENT: Duration = Duration::from_secs(60);

const SLOW: &str = "the language model of the agent wrote nothing for 60 seconds";
const EMPTY: &str = "the language model of the agent answered without any words to speak";
const NO_VOICE: &str = "the agent has no voice to speak with";
const BROKE_OFF: &str = "the provider failed before the end of the speech, which is not complete";

/// What becomes known of an answer.
pub(super) enum Told {
    /// This sentence is spoken now. Its audio follows.
    Says(String),
    /// Audio, mono PCM at [`RATE`].
    Audio(Bytes),
    /// It is over.
    Over(Result<(), ApiError>),
}

/// How an answer is spoken.
#[derive(Debug, Clone)]
pub(super) struct Speaks {
    /// The chain of text to speech, or `provider/model`.
    pub(super) model: String,
    pub(super) voice: Option<String>,
    pub(super) language: Option<String>,
}

/// The task that answers, from outside.
pub(super) struct Reply {
    pub(super) told: mpsc::Receiver<Told>,
    /// Ends it when this is dropped.
    _task: Task,
}

impl Reply {
    /// Answers `messages` from now on.
    pub(super) fn begin(
        parts: Parts,
        model: ChatModel,
        messages: Vec<Message>,
        speaks: Speaks,
    ) -> Self {
        let (sender, told) = mpsc::channel(WAITING);
        let task = Task(tokio::spawn(async move {
            let over = answer(&parts, &model, &messages, &speaks, &sender).await;
            // Nobody hears it only when the answer was stopped.
            let _ = sender.send(Told::Over(over)).await;
        }));
        Self { told, _task: task }
    }
}

async fn answer(
    parts: &Parts,
    model: &ChatModel,
    messages: &[Message],
    speaks: &Speaks,
    sender: &mpsc::Sender<Told>,
) -> Result<(), ApiError> {
    let (sentence, mut sentences) = mpsc::channel::<String>(WAITING);
    let writing = write(model, messages, sentence);
    let speaking = async move {
        while let Some(text) = sentences.recv().await {
            speak(parts, speaks, text, sender).await?;
        }
        Ok(())
    };
    // What was written before the model failed is still spoken.
    let (wrote, spoke) = tokio::join!(writing, speaking);
    spoke.and(wrote)
}

/// Asks the model, and gives `sentences` each one as it is complete.
async fn write(
    model: &ChatModel,
    messages: &[Message],
    sentences: mpsc::Sender<String>,
) -> Result<(), ApiError> {
    let slow = |_| ApiError::new(Code::ProviderTimeout, SLOW);
    let writing = async {
        let mut answer = timeout(SILENT, model.answer(messages))
            .await
            .map_err(slow)?
            .map_err(|error| unanswered(error.kind()))?;
        let mut held = Sentences::default();
        let mut any = false;
        loop {
            let written = timeout(SILENT, answer.next())
                .await
                .map_err(slow)?
                .map_err(|error| unanswered(error.kind()))?;
            let over = written.is_none();
            let pieces = match written {
                Some(text) => held.push(&text),
                None => held.end().into_iter().collect(),
            };
            for piece in pieces {
                any = true;
                if sentences.send(piece).await.is_err() {
                    return Ok(());
                }
            }
            if over {
                let empty = ApiError::new(Code::ProviderError, EMPTY);
                return if any { Ok(()) } else { Err(empty) };
            }
        }
    };
    tokio::select! {
        // The speech failed, which says why.
        () = sentences.closed() => Ok(()),
        wrote = writing => wrote,
    }
}

/// The error for a language model that failed with `kind`.
fn unanswered(kind: ErrorKind) -> ApiError {
    let message = match kind {
        ErrorKind::Auth => "the language model of the agent refused its key",
        ErrorKind::Quota => "the language model of the agent takes no more requests for now",
        ErrorKind::Timeout => "the language model of the agent did not answer in time",
        ErrorKind::Transport => {
            "the language model of the agent could not be reached, or broke off"
        }
        ErrorKind::InvalidRequest => {
            "the language model of the agent refused the request, or its server knows no such model"
        }
        ErrorKind::InvalidResponse => {
            "the server of the language model does not answer as OpenAI's chat completions do"
        }
        _ => "the language model of the agent failed",
    };
    ApiError::new(Code::of_kind(kind), message)
}

/// Speaks `text` with a request of its own.
async fn speak(
    parts: &Parts,
    speaks: &Speaks,
    text: String,
    sender: &mpsc::Sender<Told>,
) -> Result<(), ApiError> {
    let sent = speaks.language.as_deref();
    let asked = Request::Speech(&text);
    let route = Route::find(&parts.state, &speaks.model, sent, asked).map_err(|answer| {
        let code = answer.extensions().get::<Code>().copied();
        ApiError::of(code.unwrap_or(Code::ChainExhausted))
    })?;
    let voice = speaks.voice.as_deref().or(route.default_voice());
    let voice = voice.ok_or_else(|| ApiError::new(Code::InvalidRequest, NO_VOICE))?;
    let request = TtsRequest {
        model: speaks.model.clone(),
        input: text.clone(),
        voice: voice.to_owned(),
        language: route.language().map(|language| language.code.to_owned()),
        format: AudioFormat::Wav,
        speed: None,
        instructions: None,
    };
    let mut part = parts.begin(&route, ChainKind::Tts);
    if let Some(facts) = part.facts() {
        facts.characters = u64::try_from(text.chars().count()).ok();
    }
    let chain = route.chain();
    let routed = chain
        .stream(request, Arc::new(RandomJitter))
        .await
        .map_err(|error| {
            part.failed(&error);
            ApiError::of_chain(&error)
        })?;
    let mut speech = routed.value;
    part.sounds(&speech, &routed.attempts);
    let mut sound = Sound::default();
    let mut says = Some(text);
    loop {
        let bytes = speech.next().await;
        part.heard(&speech, &routed.attempts);
        let (audio, over) = match bytes {
            Ok(Some(bytes)) => match sound.push(&bytes) {
                Ok(audio) => (audio, false),
                Err(message) => {
                    part.broke();
                    return Err(ApiError::new(Code::ProviderError, message));
                }
            },
            Ok(None) => (sound.end(), true),
            Err(error) => {
                part.broke();
                return Err(ApiError::new(Code::of_kind(error.kind()), BROKE_OFF));
            }
        };
        if over {
            part.done();
        }
        if !audio.is_empty()
            && let Some(text) = says.take()
        {
            let _ = sender.send(Told::Says(text)).await;
        }
        let mut left = audio;
        while !left.is_empty() {
            let piece = left.split_to(left.len().min(PIECE));
            let _ = sender.send(Told::Audio(piece)).await;
        }
        if over {
            return Ok(());
        }
    }
}
