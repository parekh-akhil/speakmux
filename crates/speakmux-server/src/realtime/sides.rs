//! The two sides of an open session: what the client sends goes to the
//! provider, and what the provider says goes to the client.

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use axum::extract::ws::WebSocket;
use bytes::Bytes;
use futures_util::stream::SplitStream;
use speakmux_core::routing::live::{Hearing, Said};
use speakmux_core::routing::target::TargetId;
use speakmux_core::routing::trace::Attempt;
use speakmux_core::speech::{LiveEvent, ProviderError};
use tokio::time::{Instant, sleep_until, timeout};

use super::asked::{self, Asked, Got, Sent};
use super::items::Items;
use super::session::IDLE;
use super::settings::Settings;
use super::voice::{Opened, Voice};
use crate::app::AppState;
use crate::error::{ApiError, Code};
use crate::listen::Lifetime;
use crate::log::millis;
use crate::usage;

/// The most audio held while a provider opens its session, in seconds. Past
/// it the gateway reads no more until the session is open.
const HELD_SECONDS: usize = 5;

/// How long the last words may take once no more audio comes.
pub(super) const LAST_WORDS: Duration = Duration::from_secs(5);

/// How long a session goes without audio before its provider is asked to
/// keep it open.
pub(super) const KEEP_OPEN: Duration = Duration::from_secs(4);

const OPEN_ALREADY: &str = "the settings of an open session cannot be changed; open another one";
const NO_AUDIO: &str = "there is no audio to end: none came since the last \
                        `input_audio_buffer.commit`";
const TOO_LONG: &str = "the live transcription reached `max_session_seconds`";
const BROKE_OFF: &str = "the provider failed during the live transcription, which is not complete";

/// How a session ended.
pub(super) enum End {
    /// The client closed it.
    Closed,
    /// The connection to the client was lost.
    Lost,
    /// A time limit, with the message that says which.
    Expired(&'static str),
    /// The server stops.
    Stopped,
    /// No provider opened a session.
    Refused(ApiError),
    /// The provider failed after it had opened one.
    Broke(ApiError),
}

/// What a client asked of an open session.
pub(super) enum Step {
    Audio(Bytes),
    Commit,
}

/// The steps that wait for a provider to open its session.
pub(super) struct Held {
    pub(super) steps: VecDeque<Step>,
    pub(super) bytes: usize,
    pub(super) most: usize,
}

/// What becomes of a client's messages once its settings are known.
pub(super) struct Ear<'e> {
    pub(super) voice: &'e Voice,
    pub(super) items: &'e Mutex<Items>,
    pub(super) settings: &'e Settings,
    /// Whether audio came since the last end of a phrase.
    pub(super) audio: bool,
}

/// When the first audio came, and the first words.
#[derive(Default)]
pub(super) struct First {
    audio: OnceLock<Instant>,
    words: OnceLock<Instant>,
}

pub(super) fn broke(error: &ProviderError) -> End {
    End::Broke(ApiError::new(Code::of_kind(error.kind()), BROKE_OFF))
}

impl Held {
    pub(super) fn at(sample_rate: u32) -> Self {
        let rate = usize::try_from(sample_rate).unwrap_or(usize::MAX);
        Self {
            steps: VecDeque::new(),
            bytes: 0,
            most: rate.saturating_mul(2 * HELD_SECONDS),
        }
    }

    pub(super) fn has_room(&self) -> bool {
        self.bytes < self.most
    }

    pub(super) fn push(&mut self, step: Step) {
        // The end of a phrase counts too, so that many of them end as well.
        self.bytes += match &step {
            Step::Audio(audio) => audio.len(),
            Step::Commit => 2,
        };
        self.steps.push_back(step);
    }
}

impl First {
    pub(super) fn note(&self, step: &Step) {
        if matches!(step, Step::Audio(_)) {
            self.audio.get_or_init(Instant::now);
        }
    }

    /// The first words are here.
    pub(super) fn word(&self) {
        self.words.get_or_init(Instant::now);
    }

    /// The time from the first audio to the first words.
    pub(super) fn took(&self) -> Option<u64> {
        let (audio, words) = (self.audio.get()?, self.words.get()?);
        Some(millis(words.saturating_duration_since(*audio)))
    }
}

pub(super) fn locked<T>(shared: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Ear<'_> {
    /// What a message asks of the session, after saying what is to be said
    /// of it. `opened` is who transcribes, once that is known.
    pub(super) async fn take(
        &mut self,
        sent: Sent,
        opened: Option<&Mutex<Opened>>,
    ) -> Option<Step> {
        let error = match sent.asked {
            Ok(Asked::Append(audio)) => {
                self.audio = true;
                return Some(Step::Audio(audio));
            }
            Ok(Asked::Commit) if self.audio => {
                self.audio = false;
                let ended = locked(self.items).commit();
                self.voice.committed(&ended).await;
                return Some(Step::Commit);
            }
            Ok(Asked::Commit) => ApiError::new(Code::InvalidRequest, NO_AUDIO),
            Ok(Asked::Update(session)) => match (Settings::read(session.as_ref()), opened) {
                (Ok(again), Some(opened)) if again == *self.settings => {
                    let opened = locked(opened).clone();
                    self.voice.updated(self.settings, &opened).await;
                    return None;
                }
                // The answer to the first one is still to come.
                (Ok(again), None) if again == *self.settings => return None,
                (Ok(_), _) => ApiError::new(Code::InvalidRequest, OPEN_ALREADY),
                (Err(error), _) => error,
            },
            Err(error) => error,
        };
        self.voice.error(&error, sent.event_id).await;
        None
    }
}

/// The client's side of an open session.
pub(super) struct Listening<'l> {
    pub(super) ear: Ear<'l>,
    pub(super) held: VecDeque<Step>,
    pub(super) first: &'l First,
    pub(super) opened: &'l Mutex<Opened>,
    pub(super) ends: Instant,
    pub(super) idle: Duration,
    pub(super) lifetime: Lifetime,
}

impl Listening<'_> {
    /// Passes on what the client sends until it ends the session, a limit is
    /// reached or the server stops, then says that no more audio comes. An
    /// error is that of a lost provider.
    pub(super) async fn listen(
        mut self,
        reader: &mut SplitStream<WebSocket>,
        hearing: &mut Hearing,
    ) -> Result<End, ProviderError> {
        while let Some(step) = self.held.pop_front() {
            pass(step, hearing).await?;
        }
        let mut audio = Instant::now();
        let mut kept = audio;
        let end = loop {
            tokio::select! {
                biased;
                () = self.lifetime.finishing() => break End::Stopped,
                () = sleep_until(self.ends) => break End::Expired(TOO_LONG),
                () = sleep_until(audio + self.idle) => break End::Expired(IDLE),
                got = asked::next(reader) => match got {
                    Got::Closed => break End::Closed,
                    Got::Lost => break End::Lost,
                    Got::Sent(sent) => {
                        let Some(step) = self.ear.take(sent, Some(self.opened)).await else {
                            continue;
                        };
                        self.first.note(&step);
                        if matches!(step, Step::Audio(_)) {
                            audio = Instant::now();
                            kept = audio;
                        }
                        pass(step, hearing).await?;
                    }
                },
                () = sleep_until(kept + KEEP_OPEN) => {
                    kept = Instant::now();
                    hearing.keep_open().await?;
                }
            }
        };
        hearing.finish().await?;
        Ok(end)
    }
}

pub(super) async fn pass(step: Step, hearing: &mut Hearing) -> Result<(), ProviderError> {
    match step {
        Step::Audio(audio) => hearing.audio(audio).await,
        Step::Commit => hearing.commit().await,
    }
}

/// What it takes to say who transcribes.
pub(super) struct Who<'w> {
    pub(super) state: &'w AppState,
    pub(super) settings: &'w Settings,
    /// The language as the client is shown it.
    pub(super) language: Option<&'w str>,
    pub(super) playground: bool,
    pub(super) finds_pauses: bool,
}

impl Who<'_> {
    /// `target` transcribes from now on, after `attempts`.
    pub(super) fn opened(&self, target: &TargetId, attempts: &[Attempt]) -> Opened {
        let rate = self.playground.then(|| {
            let prompted = self.settings.prompt.is_some();
            usage::live_rate(
                self.state.config(),
                target,
                self.language.is_some(),
                prompted,
            )
        });
        Opened::of(
            target,
            attempts,
            self.finds_pauses,
            self.language,
            rate.flatten(),
        )
    }
}

/// Tells the client what the provider says, until it has said all, and who
/// goes on when that is another.
pub(super) async fn tell(
    said: &mut Said<'_>,
    who: &Who<'_>,
    opened: &Mutex<Opened>,
    voice: &Voice,
    items: &Mutex<Items>,
    first: &First,
) -> Result<(), ProviderError> {
    while let Some(event) = said.next().await? {
        if let Some(stay) = said.moved() {
            let now = who.opened(&stay.target, &stay.attempts);
            *locked(opened) = now.clone();
            voice.updated(who.settings, &now).await;
        }
        let has_words = match &event {
            LiveEvent::SpeechStarted { .. } => false,
            LiveEvent::Partial { text } | LiveEvent::Settled { text } => !text.is_empty(),
            LiveEvent::Phrase(phrase) => !phrase.text.is_empty(),
        };
        if has_words {
            first.word();
        }
        match event {
            LiveEvent::SpeechStarted { at } => {
                let item = locked(items).heard();
                voice.speech_started(&item, at).await;
            }
            LiveEvent::Partial { text } => {
                let item = locked(items).heard();
                voice.partial(&item, &text);
            }
            LiveEvent::Settled { text } => {
                let item = locked(items).heard();
                voice.delta(&item, &text).await;
            }
            LiveEvent::Phrase(phrase) => {
                let answered = if phrase.committed {
                    locked(items).answered()
                } else {
                    None
                };
                let item = match answered {
                    Some(item) => item,
                    None if phrase.text.is_empty() => continue,
                    None => {
                        let ended = locked(items).paused();
                        voice.committed(&ended).await;
                        ended.id
                    }
                };
                voice.completed(&item, &phrase).await;
            }
        }
    }
    Ok(())
}

/// Runs both sides of an open session: `listening` ends when no more audio
/// comes, and `telling` with the last words, for which there is
/// [`LAST_WORDS`] from then on.
pub(super) async fn both(
    listening: impl Future<Output = Result<End, ProviderError>>,
    telling: impl Future<Output = Result<(), ProviderError>>,
) -> End {
    let mut listening = std::pin::pin!(listening);
    let mut telling = std::pin::pin!(telling);
    let listened = tokio::select! {
        told = &mut telling => {
            // The provider was not asked to end.
            let error = told.err().unwrap_or_else(|| {
                ProviderError::new(
                    speakmux_core::speech::ErrorKind::Upstream,
                    "the session ended by itself",
                )
            });
            return broke(&error);
        }
        listened = &mut listening => listened,
    };
    let told = timeout(LAST_WORDS, telling).await;
    match (listened, told) {
        // Why the provider was lost, when it says so.
        (_, Ok(Err(error))) | (Err(error), _) => broke(&error),
        (Ok(end), _) => end,
    }
}
