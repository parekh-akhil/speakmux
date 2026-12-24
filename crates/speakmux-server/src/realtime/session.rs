//! One session, from the open socket to its end: the settings, then the
//! opening of a session with a provider, then audio in one direction and
//! words in the other, until one side ends it or a limit is reached.

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use axum::extract::ws::{WebSocket, close_code};
use bytes::Bytes;
use futures_util::StreamExt;
use futures_util::stream::SplitStream;
use speakmux_core::config::ChainKind;
use speakmux_core::routing::language::Request;
use speakmux_core::routing::live::{Hearing, Said};
use speakmux_core::routing::time::RandomJitter;
use speakmux_core::routing::trace::ChainError;
use speakmux_core::speech::{LiveEvent, LiveRequest, ProviderError};
use speakmux_store::usage::{CLIENT_CLOSED, STREAM_BROKEN};
use tokio::time::{Instant, sleep_until, timeout};

use super::asked::{self, Asked, Got, Sent};
use super::items::Items;
use super::settings::{self, Settings};
use super::voice::{self, Opened, Voice};
use crate::app::AppState;
use crate::error::{ApiError, Code};
use crate::listen::Lifetime;
use crate::log::{Line, Routing, millis};
use crate::routed::Route;
use crate::usage::{self, Facts};

/// The most audio held while a provider opens its session, in seconds. Past
/// it the gateway reads no more until the session is open.
const HELD_SECONDS: usize = 5;

/// How long the last words may take once no more audio comes.
const LAST_WORDS: Duration = Duration::from_secs(5);

/// How long a session goes without audio before its provider is asked to
/// keep it open.
const KEEP_OPEN: Duration = Duration::from_secs(4);

/// How long a client may take to answer the end of a session.
const CLOSING: Duration = Duration::from_secs(2);

const NO_SETTINGS: &str = "the session has no settings yet: send `session.update` first";
const OPEN_ALREADY: &str = "the settings of an open session cannot be changed; open another one";
const NO_AUDIO: &str = "there is no audio to end: none came since the last \
                        `input_audio_buffer.commit`";
const IDLE: &str = "no audio came for `client_idle_seconds`, so the live transcription is over";
const TOO_LONG: &str = "the live transcription reached `max_session_seconds`";
const BROKE_OFF: &str = "the provider failed during the live transcription, which is not complete";

/// How a session ended.
enum End {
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

/// What the log keeps of a session.
#[derive(Default)]
pub(super) struct Report {
    routing: Option<Routing>,
    facts: Option<Facts>,
    code: Option<Code>,
    cut_short: Option<&'static str>,
    first_ms: Option<u64>,
}

impl Report {
    /// Adds what is known now to `line`.
    pub(super) fn complete(self, line: &mut Line) {
        line.live = true;
        line.first_ms = self.first_ms;
        line.routing = self.routing;
        line.facts = self.facts;
        line.code = self.code;
        line.cut_short = self.cut_short;
    }
}

/// Runs the session of `socket` with the settings `state` has now, whatever
/// is changed later.
///
/// The page of the gateway, the `playground`, is also told what it costs.
pub(super) async fn run(
    socket: WebSocket,
    state: &AppState,
    mut lifetime: Lifetime,
    playground: bool,
) -> Report {
    let id = id();
    let (client, mut reader) = socket.split();
    let (voice, said) = Voice::of(&id);
    let writer = tokio::spawn(voice::write(client, said));
    let mut report = Report::default();
    let mut session = Session {
        state,
        playground,
        ends: Instant::now() + state.config().streaming.max_session(),
        idle: state.config().streaming.client_idle(),
        lifetime: lifetime.clone(),
        voice,
        items: Mutex::new(Items::of(&id)),
        report: &mut report,
    };
    let stopper = writer.abort_handle();
    let whole = async {
        let end = session.until_the_end(&mut reader).await;
        session.close(end).await;
        let _ = writer.await;
        // The client's answer to the close, without which the connection
        // would be reset under the last words.
        let _ = timeout(CLOSING, async { while reader.next().await.is_some() {} }).await;
    };
    tokio::select! {
        biased;
        () = lifetime.over() => stopper.abort(),
        () = whole => {}
    }
    report
}

/// A new part for the ids of a session.
fn id() -> String {
    let mut bytes = [0_u8; 8];
    // Ids tell the events of one client apart and protect nothing, so one
    // without chance is still an id.
    let _ = getrandom::fill(&mut bytes);
    format!("{:016x}", u64::from_be_bytes(bytes))
}

struct Session<'s> {
    state: &'s AppState,
    playground: bool,
    /// When the session is over at the latest.
    ends: Instant,
    /// How long the client may send no audio.
    idle: Duration,
    lifetime: Lifetime,
    voice: Voice,
    items: Mutex<Items>,
    report: &'s mut Report,
}

/// What a client asked of an open session.
enum Step {
    Audio(Bytes),
    Commit,
}

/// The steps that wait for a provider to open its session.
struct Held {
    steps: VecDeque<Step>,
    bytes: usize,
    most: usize,
}

/// What becomes of a client's messages once its settings are known.
struct Ear<'e> {
    voice: &'e Voice,
    items: &'e Mutex<Items>,
    settings: &'e Settings,
    /// Whether audio came since the last end of a phrase.
    audio: bool,
}

/// When the first audio came, and the first words.
#[derive(Default)]
struct First {
    audio: OnceLock<Instant>,
    words: OnceLock<Instant>,
}

impl Session<'_> {
    async fn until_the_end(&mut self, reader: &mut SplitStream<WebSocket>) -> End {
        self.voice.created().await;
        let settings = match self.settings(reader).await {
            Ok(settings) => settings,
            Err(end) => return end,
        };
        // It was found when the settings were taken.
        let state = self.state;
        let Ok(route) = find(state, &settings) else {
            return End::Refused(ApiError::of(Code::ChainExhausted));
        };
        self.transcribe(reader, &settings, &route).await
    }

    /// Waits for settings that a model of the gateway can be asked for.
    async fn settings(&mut self, reader: &mut SplitStream<WebSocket>) -> Result<Settings, End> {
        let until = self.ends.min(Instant::now() + self.idle);
        loop {
            let sent = tokio::select! {
                biased;
                () = self.lifetime.finishing() => return Err(End::Stopped),
                () = sleep_until(until) => return Err(End::Expired(IDLE)),
                got = asked::next(reader) => match got {
                    Got::Sent(sent) => sent,
                    Got::Closed => return Err(End::Closed),
                    Got::Lost => return Err(End::Lost),
                },
            };
            let error = match sent.asked {
                Ok(Asked::Update(session)) => match Settings::read(session.as_ref()) {
                    Ok(settings) => match find(self.state, &settings) {
                        Ok(route) => {
                            self.report.routing = Some(route.untried());
                            self.report.code = None;
                            return Ok(settings);
                        }
                        Err(unfound) => {
                            self.report.routing = unfound.routing;
                            self.report.code = Some(unfound.error.code());
                            unfound.error
                        }
                    },
                    Err(error) => error,
                },
                Ok(Asked::Append(_) | Asked::Commit) => {
                    ApiError::new(Code::InvalidRequest, NO_SETTINGS)
                }
                Err(error) => error,
            };
            self.voice.error(&error, sent.event_id).await;
        }
    }

    /// Opens a session with a target of `route`, then transcribes until the
    /// end.
    async fn transcribe(
        &mut self,
        reader: &mut SplitStream<WebSocket>,
        settings: &Settings,
        route: &Route<'_>,
    ) -> End {
        let shown = route.language().and_then(|language| language.shown());
        self.report.facts = Some(Facts {
            side: ChainKind::Stt,
            live: true,
            audio_seconds: None,
            characters: None,
            language: shown.map(str::to_owned),
            tokens: None,
            prompted: settings.prompt.is_some(),
            provider_requests: Vec::new(),
        });
        let request = LiveRequest {
            model: settings.model.clone(),
            language: route.language().map(|language| language.code.to_owned()),
            prompt: settings.prompt.clone(),
            sample_rate: settings.sample_rate,
            turns: settings.turns,
        };
        let mut ear = Ear {
            voice: &self.voice,
            items: &self.items,
            settings,
            audio: false,
        };
        let mut held = Held::at(settings.sample_rate);
        let first = First::default();
        let opening = route.chain().live(request, &RandomJitter);
        let mut opening = std::pin::pin!(opening);
        let routed = loop {
            tokio::select! {
                biased;
                opened = &mut opening => match opened {
                    Ok(routed) => break routed,
                    Err(error) => {
                        self.attempted(error.attempts());
                        return End::Refused(failed(&error));
                    }
                },
                () = self.lifetime.finishing() => return End::Stopped,
                got = asked::next(reader), if held.has_room() => match got {
                    Got::Closed => return End::Closed,
                    Got::Lost => return End::Lost,
                    Got::Sent(sent) => {
                        if let Some(step) = ear.take(sent, None).await {
                            first.note(&step);
                            held.push(step);
                        }
                    }
                },
            }
        };
        if let Some(routing) = &mut self.report.routing {
            routing.attempts.clone_from(&routed.attempts);
        }
        let rate = self.playground.then(|| {
            let named = shown.is_some();
            let prompted = settings.prompt.is_some();
            usage::live_rate(self.state.config(), &routed.target, named, prompted)
        });
        let opened = Opened::of(&routed, shown, rate.flatten());
        self.voice.updated(settings, &opened).await;

        let (mut hearing, mut said) = routed.value;
        let ended = {
            let listening = Listening {
                ear,
                held: held.steps,
                first: &first,
                opened: &opened,
                ends: self.ends,
                idle: self.idle,
                lifetime: self.lifetime.clone(),
            };
            let telling = tell(&mut said, &self.voice, &self.items, &first);
            both(listening.listen(reader, &mut hearing), telling).await
        };
        if let Some(facts) = &mut self.report.facts {
            facts.audio_seconds = Some(hearing.heard().as_secs_f64());
            facts.provider_requests = said.provider_requests();
        }
        self.report.first_ms = first.took();
        ended
    }

    fn attempted(&mut self, attempts: &[speakmux_core::routing::trace::Attempt]) {
        if let Some(routing) = &mut self.report.routing {
            routing.attempts = attempts.to_vec();
        }
    }

    /// Says why the session ended, notes it for the log and closes it.
    async fn close(self, end: End) {
        let code = match end {
            End::Closed => return,
            End::Lost => {
                self.report.cut_short = Some(CLIENT_CLOSED);
                return;
            }
            End::Expired(message) => {
                let error = ApiError::new(Code::SessionExpired, message);
                self.voice.error(&error, None).await;
                close_code::NORMAL
            }
            End::Stopped => close_code::AWAY,
            End::Refused(error) => {
                self.report.code = Some(error.code());
                self.voice.error(&error, None).await;
                close_code::ERROR
            }
            End::Broke(error) => {
                self.report.cut_short = Some(STREAM_BROKEN);
                self.voice.error(&error, None).await;
                close_code::ERROR
            }
        };
        self.voice.close(code).await;
    }
}

/// A model that cannot serve a session.
struct Unfound {
    error: ApiError,
    /// What the log keeps of it.
    routing: Option<Routing>,
}

/// The route of `settings`.
fn find<'r>(state: &'r AppState, settings: &'r Settings) -> Result<Route<'r>, Box<Unfound>> {
    let sent = settings.language.as_deref();
    Route::find(state, &settings.model, sent, Request::Transcription).map_err(|mut answer| {
        let kept = answer.extensions_mut();
        let code = kept.get::<Code>().copied().unwrap_or(Code::ChainExhausted);
        Box::new(Unfound {
            error: ApiError::of(code).with_param(settings::MODEL),
            routing: kept.remove::<Routing>(),
        })
    })
}

/// What to say of a chain that opened no session.
fn failed(error: &ChainError) -> ApiError {
    let answer = ApiError::of(Code::of_chain(error));
    if answer.code() == Code::UnsupportedLanguage {
        answer.with_param(settings::LANGUAGE)
    } else {
        answer
    }
}

fn broke(error: &ProviderError) -> End {
    End::Broke(ApiError::new(Code::of_kind(error.kind()), BROKE_OFF))
}

impl Held {
    fn at(sample_rate: u32) -> Self {
        let rate = usize::try_from(sample_rate).unwrap_or(usize::MAX);
        Self {
            steps: VecDeque::new(),
            bytes: 0,
            most: rate.saturating_mul(2 * HELD_SECONDS),
        }
    }

    fn has_room(&self) -> bool {
        self.bytes < self.most
    }

    fn push(&mut self, step: Step) {
        // The end of a phrase counts too, so that many of them end as well.
        self.bytes += match &step {
            Step::Audio(audio) => audio.len(),
            Step::Commit => 2,
        };
        self.steps.push_back(step);
    }
}

impl First {
    fn note(&self, step: &Step) {
        if matches!(step, Step::Audio(_)) {
            self.audio.get_or_init(Instant::now);
        }
    }

    /// The time from the first audio to the first words.
    fn took(&self) -> Option<u64> {
        let (audio, words) = (self.audio.get()?, self.words.get()?);
        Some(millis(words.saturating_duration_since(*audio)))
    }
}

fn locked(items: &Mutex<Items>) -> std::sync::MutexGuard<'_, Items> {
    items.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Ear<'_> {
    /// What a message asks of the session, after saying what is to be said
    /// of it. `opened` is who transcribes, once that is known.
    async fn take(&mut self, sent: Sent, opened: Option<&Opened>) -> Option<Step> {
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
                    self.voice.updated(self.settings, opened).await;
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
struct Listening<'l> {
    ear: Ear<'l>,
    held: VecDeque<Step>,
    first: &'l First,
    opened: &'l Opened,
    ends: Instant,
    idle: Duration,
    lifetime: Lifetime,
}

impl Listening<'_> {
    /// Passes on what the client sends until it ends the session, a limit is
    /// reached or the server stops, then says that no more audio comes. An
    /// error is that of a lost provider.
    async fn listen(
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

async fn pass(step: Step, hearing: &mut Hearing) -> Result<(), ProviderError> {
    match step {
        Step::Audio(audio) => hearing.audio(audio).await,
        Step::Commit => hearing.commit().await,
    }
}

/// Tells the client what the provider says, until it has said all.
async fn tell(
    said: &mut Said,
    voice: &Voice,
    items: &Mutex<Items>,
    first: &First,
) -> Result<(), ProviderError> {
    while let Some(event) = said.next().await? {
        let has_words = match &event {
            LiveEvent::SpeechStarted { .. } => false,
            LiveEvent::Partial { text } | LiveEvent::Settled { text } => !text.is_empty(),
            LiveEvent::Phrase(phrase) => !phrase.text.is_empty(),
        };
        if has_words {
            first.words.get_or_init(Instant::now);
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
async fn both(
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
