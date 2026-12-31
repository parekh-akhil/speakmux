//! `GET /v1/realtime?model=<agent>`: a spoken conversation with a voice agent
//! of the file, over a WebSocket, as OpenAI's Realtime API holds one
//! (decision record 0021).
//!
//! The person's speech goes through the agent's chain of speech to text
//! (`ears.rs`), what they said to its language model, and the answer,
//! sentence by sentence, through its chain of text to speech (`reply.rs`).
//!
//! # What a client sends
//!
//! | Message | What it does |
//! | --- | --- |
//! | `session.update` | Changes the instructions, the voice, the format of the audio and who ends a phrase (`settings.rs`) |
//! | `input_audio_buffer.append` | `audio`: base64 of mono PCM, signed 16-bit little-endian |
//! | `input_audio_buffer.commit` | Ends the phrase |
//! | `response.create` | Asks for an answer now, once every phrase that was ended is transcribed |
//! | `response.cancel` | Stops the answer under way |
//! | `conversation.item.create` | Adds a message of text, of the person or of the agent |
//! | `conversation.item.truncate` | Says how much of an answer was heard before the person spoke over it |
//!
//! # What the gateway sends
//!
//! Its events are those of OpenAI, with `speakmux.transcript.partial` for the
//! words so far, which may still change (`events.rs`). The audio of an answer
//! comes faster than it plays, so the client must stop playing when
//! `input_audio_buffer.speech_started` comes.
//!
//! # Turns
//!
//! An answer starts when a phrase ends that has words, and it stops when the
//! person speaks: at the first words of a live transcription, or at the
//! first loud sound of 160 ms when the gateway finds the pauses. A client
//! that leaves the end of phrases to itself asks for each answer.
//!
//! # When something fails
//!
//! An answer that fails ends with `response.done` and the reason, and the
//! conversation goes on. The session ends only when nothing can hear the
//! person any more, or as a live transcription does.

mod asked;
mod conversation;
mod ears;
mod events;
mod parts;
mod pauses;
mod reply;
mod sentences;
mod settings;
mod sound;

use std::future::pending;
use std::time::Duration;

use axum::extract::ws::WebSocket;
use futures_util::StreamExt;
use futures_util::stream::SplitStream;
use speakmux_core::config::AgentConfig;
use speakmux_providers::chat::{ChatModel, Role};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep_until, timeout};

use self::asked::Asked;
use self::conversation::Conversation;
use self::ears::{Ears, Heard, Hears};
use self::events::{Answering, Events, Stopped};
use self::parts::Parts;
use self::reply::{Reply, Speaks, Told};
use self::settings::Settings;
use super::asked::Got;
use super::items::Items;
use super::session::{CLOSING, Report, close, id};
use super::sides::{End, LAST_WORDS, Step};
use super::voice::{self, Voice};
use crate::app::AppState;
use crate::error::{ApiError, Code};
use crate::listen::Lifetime;
use crate::log::{Arrival, Routing};

const IDLE: &str = "nothing came for `client_idle_seconds`, so the conversation is over";
const TOO_LONG: &str = "the conversation reached `max_session_seconds`";
const NO_AUDIO: &str = "there is no audio to end: none came since the last \
                        `input_audio_buffer.commit`";
const ANSWERS_ALREADY: &str = "the agent is answering already: wait for `response.done`, or send \
                               `response.cancel` first";
const NO_ANSWER: &str = "the agent is not answering, so there is nothing to cancel";
const NO_ITEM: &str = "the conversation has no answer with this `item_id`";
const SAME_ID: &str = "the conversation already has an item with this `id`";

/// A task that ends when this is dropped.
struct Task(JoinHandle<()>);

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Holds the conversation of `socket` with the agent `name`, with the
/// settings `state` has now, whatever is changed later.
pub(super) async fn run(
    socket: WebSocket,
    state: AppState,
    mut lifetime: Lifetime,
    arrival: Arrival,
    name: &str,
) -> Report {
    let mut report = Report::default();
    report.routing = Some(Routing::of(name));
    // The agent was found when the session was let in.
    let known = state.config().agents.get(name).cloned();
    let Some((agent, model)) = known.zip(state.agent(name).cloned()) else {
        return report;
    };
    let id = id();
    let (client, mut reader) = socket.split();
    let (voice, said) = Voice::of(&id);
    let mut writer = tokio::spawn(voice::write(client, said));
    let streaming = &state.config().streaming;
    let talk = Talk {
        ends: Instant::now() + streaming.max_session(),
        idle: streaming.client_idle(),
        lifetime: lifetime.clone(),
        settings: Settings::of(&agent),
        agent,
        model,
        parts: Parts {
            state: state.clone(),
            arrival,
        },
        events: Events::new(voice, &id, name),
        items: Items::of(&id),
        said: Conversation::default(),
        ears: None,
        audio: false,
        speaking: false,
        sound_at: None,
        wanted: None,
        answering: None,
        active: Instant::now(),
    };
    let whole = async {
        let (voice, end) = talk.until_the_end(&mut reader).await;
        close(&mut report, voice, end).await;
        // A client that reads no more is not waited for.
        if timeout(LAST_WORDS, &mut writer).await.is_err() {
            writer.abort();
        }
        let _ = timeout(CLOSING, async { while reader.next().await.is_some() {} }).await;
    };
    tokio::select! {
        biased;
        () = lifetime.over() => {}
        () = whole => {}
    }
    report
}

/// An answer that is to be given, with instructions of its own.
struct Wanted {
    instructions: Option<String>,
}

/// One conversation.
struct Talk {
    agent: AgentConfig,
    model: ChatModel,
    parts: Parts,
    settings: Settings,
    events: Events,
    items: Items,
    said: Conversation,
    /// What hears the person, from the first audio on.
    ears: Option<Ears>,
    /// Whether audio came since the client last ended a phrase.
    audio: bool,
    /// Whether the person speaks now.
    speaking: bool,
    /// When a sound came that may be speech, in milliseconds.
    sound_at: Option<u64>,
    wanted: Option<Wanted>,
    answering: Option<(Reply, Answering)>,
    /// When something last happened, or the end of the last answer when it is
    /// played.
    active: Instant,
    ends: Instant,
    idle: Duration,
    lifetime: Lifetime,
}

/// The next of what is heard; never without ears.
async fn heard(ears: &mut Option<Ears>) -> Heard {
    match ears {
        // The task says why it ends before it does.
        Some(ears) => match ears.heard.recv().await {
            Some(heard) => heard,
            None => pending().await,
        },
        None => pending().await,
    }
}

/// The next of the answer under way; never without one.
async fn told(answering: &mut Option<(Reply, Answering)>) -> Told {
    match answering {
        Some((reply, _)) => match reply.told.recv().await {
            Some(told) => told,
            // Only a fault of the task ends it without a word.
            None => Told::Over(Err(ApiError::of(Code::ProviderError))),
        },
        None => pending().await,
    }
}

impl Talk {
    /// Holds the conversation until something ends it. Gives where the
    /// reason is said.
    async fn until_the_end(mut self, reader: &mut SplitStream<WebSocket>) -> (Voice, End) {
        self.events.created(&self.settings).await;
        let end = loop {
            if self.events.lost() {
                break End::Lost;
            }
            self.answer_when_due().await;
            // While the provider takes no more audio, no more is read.
            let room = self
                .ears
                .as_ref()
                .is_none_or(|ears| ears.steps.capacity() > 0);
            tokio::select! {
                biased;
                () = self.lifetime.finishing() => break End::Stopped,
                () = sleep_until(self.ends) => break End::Expired(TOO_LONG),
                heard = heard(&mut self.ears) => {
                    if let Some(end) = self.heard(heard).await {
                        break end;
                    }
                }
                got = super::asked::message(reader), if room => match got {
                    Got::Closed => break End::Closed,
                    Got::Lost => break End::Lost,
                    Got::Sent(Ok(text)) => {
                        let sent = asked::read(text.as_str());
                        let done = match sent.asked {
                            Ok(asked) => self.asked(asked).await,
                            Err(error) => Err(error),
                        };
                        if let Err(error) = done {
                            self.events.error(&error, sent.event_id).await;
                        }
                    }
                    Got::Sent(Err(error)) => self.events.error(&error, None).await,
                },
                told = told(&mut self.answering) => self.told(told).await,
                () = sleep_until(self.active + self.idle), if self.answering.is_none() => {
                    break End::Expired(IDLE);
                }
            }
        };
        self.stop(Stopped::Over).await;
        if let Some(Ears {
            steps, mut task, ..
        }) = self.ears.take()
        {
            // The task writes what its last words cost.
            drop(steps);
            let _ = timeout(LAST_WORDS + CLOSING, &mut task.0).await;
        }
        (self.events.into_voice(), end)
    }

    /// Something happened now.
    fn is_active(&mut self) {
        self.active = self.active.max(Instant::now());
    }

    /// Does what the client asked.
    async fn asked(&mut self, asked: Asked) -> Result<(), ApiError> {
        self.is_active();
        let invalid = |message| ApiError::new(Code::InvalidRequest, message);
        match asked {
            Asked::Update(session) => {
                self.settings = self
                    .settings
                    .updated(session.as_ref(), self.ears.is_some())?;
                self.events.updated(&self.settings).await;
            }
            Asked::Append(audio) => {
                self.audio = true;
                self.hear(Step::Audio(audio)).await;
            }
            Asked::Commit if self.audio => {
                self.audio = false;
                self.speaking = false;
                let ended = self.items.commit();
                self.events.committed(&ended).await;
                self.hear(Step::Commit).await;
            }
            Asked::Commit => return Err(invalid(NO_AUDIO)),
            Asked::Answer(instructions) => {
                if self.answering.is_some() || self.wanted.is_some() {
                    return Err(invalid(ANSWERS_ALREADY));
                }
                self.speaking = false;
                self.wanted = Some(Wanted { instructions });
            }
            Asked::Cancel => {
                let waited = self.wanted.take().is_some();
                if !self.stop(Stopped::Cancelled).await && !waited {
                    return Err(invalid(NO_ANSWER));
                }
            }
            Asked::Add { id, role, text } => {
                if id.as_deref().is_some_and(|id| self.said.has(id)) {
                    return Err(invalid(SAME_ID).with_param("item.id"));
                }
                let item = self.items.other(id);
                self.said.add(&item.id, role, &text);
                self.events.added(&item, role, &text).await;
            }
            Asked::Truncate { id, ms } => {
                let under_way = self.answering.as_ref();
                if under_way.is_some_and(|(_, answering)| answering.item == id) {
                    self.stop(Stopped::Cancelled).await;
                }
                if !self.said.truncate(&id, ms) {
                    return Err(invalid(NO_ITEM).with_param("item_id"));
                }
                self.events.truncated(&id, ms).await;
            }
        }
        Ok(())
    }

    /// Gives `step` to what hears the person, which starts with it.
    async fn hear(&mut self, step: Step) {
        let ears = self.ears.get_or_insert_with(|| {
            let input = &self.settings.input;
            let hears = Hears {
                model: self.agent.listen.model(),
                language: input.language.clone(),
                rate: input.rate,
                silence_ms: input.silence_ms,
            };
            Ears::open(self.parts.clone(), hears)
        });
        // There was room for it, unless the task is over, which it says.
        let _ = ears.steps.send(step).await;
    }

    /// Takes what was heard. An end when it ends the session.
    async fn heard(&mut self, heard: Heard) -> Option<End> {
        match heard {
            Heard::Sound(at) => self.sound_at = Some(at),
            Heard::Began(at) => self.began(Some(at)).await,
            Heard::Partial(text) => {
                if !text.trim().is_empty() {
                    self.began(None).await;
                }
                let item = self.items.heard();
                self.events.partial(&item, &text);
            }
            Heard::Settled(text) => {
                if !text.trim().is_empty() {
                    self.began(None).await;
                }
                let item = self.items.heard();
                self.events.delta(&item, &text).await;
            }
            Heard::Paused(at) => {
                self.speaking = false;
                let ended = self.items.commit();
                self.events.stopped(&ended.id, Some(at)).await;
                self.events.committed(&ended).await;
            }
            Heard::Phrase { text, awaited } => {
                let answered = if awaited { self.items.answered() } else { None };
                self.phrase(answered, text.trim()).await;
            }
            Heard::Missed(error) => {
                if let Some(item) = self.items.answered() {
                    self.events.missed(&item, &error).await;
                }
            }
            Heard::Note(error) => self.events.error(&error, None).await,
            Heard::Broke(error) => return Some(End::Broke(error)),
        }
        None
    }

    /// The person speaks: an answer under way stops.
    async fn began(&mut self, at: Option<u64>) {
        // The last words of a phrase the client has ended are none of a new
        // one.
        if self.speaking || (at.is_none() && self.items.waits()) {
            return;
        }
        self.speaking = true;
        let item = self.items.begun();
        let at = at.or(self.sound_at.take());
        self.events.started(&item, at).await;
        if self.settings.interrupts {
            self.stop(Stopped::Interrupted).await;
        }
    }

    /// All words of a phrase are here: of the one with the id `answered`, or
    /// of one that a provider ended.
    async fn phrase(&mut self, answered: Option<String>, text: &str) {
        let by_client = self.settings.input.silence_ms.is_none();
        let item = if let Some(item) = answered {
            item
        } else {
            self.sound_at = None;
            if text.is_empty() {
                self.speaking = false;
                return;
            }
            // A short phrase may come whole.
            self.began(None).await;
            self.speaking = false;
            let ended = self.items.paused();
            self.events.stopped(&ended.id, None).await;
            self.events.committed(&ended).await;
            ended.id
        };
        self.events.completed(&item, text).await;
        if text.is_empty() {
            return;
        }
        self.said.add(&item, Role::User, text);
        if self.settings.answers && !by_client && self.wanted.is_none() {
            self.wanted = Some(Wanted { instructions: None });
        }
    }

    /// Starts the answer that is wanted, unless one is under way, the person
    /// speaks or words are still to come.
    async fn answer_when_due(&mut self) {
        if self.answering.is_some() || self.speaking || self.items.waits() {
            return;
        }
        let Some(wanted) = self.wanted.take() else {
            return;
        };
        let instructions = wanted
            .instructions
            .as_deref()
            .or(self.settings.instructions.as_deref())
            .or(self.agent.instructions.as_deref());
        let language = self.settings.input.language.as_deref();
        let messages = self.said.messages(instructions, language);
        let speaks = Speaks {
            model: self.agent.speak.model(),
            voice: self.settings.voice.clone(),
            language: self.settings.input.language.clone(),
        };
        let item = self.items.other(None);
        self.said.add(&item.id, Role::Assistant, "");
        let answering = self.events.answers(item).await;
        let reply = Reply::begin(self.parts.clone(), self.model.clone(), messages, speaks);
        self.answering = Some((reply, answering));
    }

    /// Takes what became known of the answer under way.
    async fn told(&mut self, told: Told) {
        let Some((_, answering)) = &mut self.answering else {
            return;
        };
        match told {
            Told::Says(text) => {
                let added = self.said.say(&answering.item, &text);
                self.events.says(answering, &added).await;
            }
            Told::Audio(audio) => {
                self.events.sounds(answering, &audio).await;
                self.said.sounded(&answering.item, answering.millis());
            }
            Told::Over(over) => {
                let plays = Duration::from_millis(answering.millis());
                self.active = Instant::now() + plays;
                let stopped = over.err().map(Stopped::Failed);
                self.end_answer(stopped).await;
            }
        }
    }

    /// Stops the answer under way for the reason `why`. `false` when there is
    /// none.
    async fn stop(&mut self, why: Stopped) -> bool {
        self.end_answer(Some(why)).await
    }

    async fn end_answer(&mut self, stopped: Option<Stopped>) -> bool {
        let Some((reply, answering)) = self.answering.take() else {
            return false;
        };
        drop(reply);
        let text = self.said.text(&answering.item).to_owned();
        self.events.over(answering, &text, stopped).await;
        true
    }
}
