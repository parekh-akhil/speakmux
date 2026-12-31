//! One session, from the open socket to its end: the settings, then the
//! opening of a session with a provider, then both of its [`sides`](super::sides),
//! until one of them ends it or a limit is reached.

use std::sync::Mutex;
use std::time::Duration;

use axum::extract::ws::{WebSocket, close_code};
use futures_util::StreamExt;
use futures_util::stream::SplitStream;
use speakmux_core::config::ChainKind;
use speakmux_core::routing::language::Request;
use speakmux_core::routing::live::Stay;
use speakmux_core::routing::time::RandomJitter;
use speakmux_core::routing::trace::{Attempt, ChainError};
use speakmux_core::speech::LiveRequest;
use speakmux_store::usage::{CLIENT_CLOSED, STREAM_BROKEN};
use tokio::time::{Instant, sleep_until, timeout};

use super::asked::{self, Asked, Got};
use super::items::Items;
use super::settings::{self, Settings};
use super::sides::{Ear, End, First, Held, Listening, Who, both, tell};
use super::voice::{self, Voice};
use crate::app::AppState;
use crate::error::{ApiError, Code};
use crate::listen::Lifetime;
use crate::log::{Earlier, Line, Routing};
use crate::routed::Route;
use crate::usage::Facts;

/// How long a client may take to answer the end of a session.
pub(super) const CLOSING: Duration = Duration::from_secs(2);

const NO_SETTINGS: &str = "the session has no settings yet: send `session.update` first";
pub(super) const IDLE: &str =
    "no audio came for `client_idle_seconds`, so the live transcription is over";

/// What the log keeps of a session.
#[derive(Default)]
pub(super) struct Report {
    pub(super) routing: Option<Routing>,
    facts: Option<Facts>,
    earlier: Vec<Earlier>,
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
        line.earlier = self.earlier;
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
        close(session.report, session.voice, end).await;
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
pub(super) fn id() -> String {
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
        let who = Who {
            state: self.state,
            settings,
            language: shown,
            playground: self.playground,
            finds_pauses: routed.value.0.finds_pauses(),
        };
        let opened = who.opened(&routed.target, &routed.attempts);
        self.voice.updated(settings, &opened).await;

        let (mut hearing, mut said) = routed.value;
        let ended = {
            let opened = Mutex::new(opened);
            let listening = Listening {
                ear,
                held: held.steps,
                first: &first,
                opened: &opened,
                ends: self.ends,
                idle: self.idle,
                lifetime: self.lifetime.clone(),
            };
            let telling = tell(&mut said, &who, &opened, &self.voice, &self.items, &first);
            both(listening.listen(reader, &mut hearing), telling).await
        };
        self.stayed(said.stays());
        self.report.first_ms = first.took();
        ended
    }

    /// Notes who heard the session.
    fn stayed(&mut self, stays: Vec<Stay>) {
        let facts = self.report.facts.as_ref();
        let Some((attempts, earlier, facts)) = facts.and_then(|facts| of_stays(stays, facts))
        else {
            return;
        };
        if let Some(routing) = &mut self.report.routing {
            routing.attempts = attempts;
        }
        self.report.earlier = earlier;
        self.report.facts = Some(facts);
    }

    fn attempted(&mut self, attempts: &[Attempt]) {
        if let Some(routing) = &mut self.report.routing {
            routing.attempts = attempts.to_vec();
        }
    }
}

/// Says why a session ended, notes it for the log and closes it.
pub(super) async fn close(report: &mut Report, voice: Voice, end: End) {
    let code = match end {
        End::Closed => return,
        End::Lost => {
            report.cut_short = Some(CLIENT_CLOSED);
            return;
        }
        End::Expired(message) => {
            let error = ApiError::new(Code::SessionExpired, message);
            voice.error(&error, None).await;
            close_code::NORMAL
        }
        End::Stopped => close_code::AWAY,
        End::Refused(error) => {
            report.code = Some(error.code());
            voice.error(&error, None).await;
            close_code::ERROR
        }
        End::Broke(error) => {
            report.cut_short = Some(STREAM_BROKEN);
            voice.error(&error, None).await;
            close_code::ERROR
        }
    };
    voice.close(code).await;
}

/// Who heard a session: the attempts of all of `stays`, those before the last
/// as earlier ones, and the `facts` of the last. `None` without any.
pub(super) fn of_stays(
    stays: Vec<Stay>,
    facts: &Facts,
) -> Option<(Vec<Attempt>, Vec<Earlier>, Facts)> {
    let attempts = stays.iter().flat_map(|stay| &stay.attempts).cloned();
    let attempts = attempts.collect();
    let mut heard = stays.into_iter().map(|stay| Earlier {
        attempts: stay.attempts.len(),
        facts: Facts {
            audio_seconds: Some(stay.heard.as_secs_f64()),
            provider_requests: stay.provider_requests,
            ..facts.clone()
        },
        lasted: stay.lasted,
        cut_short: stay.broke.then_some(STREAM_BROKEN),
    });
    let last = heard.next_back()?.facts;
    Some((attempts, heard.collect(), last))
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
    let answer = ApiError::of_chain(error);
    if answer.code() == Code::UnsupportedLanguage {
        answer.with_param(settings::LANGUAGE)
    } else {
        answer
    }
}
