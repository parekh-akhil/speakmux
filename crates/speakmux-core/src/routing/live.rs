//! Transcription of speech while it is spoken: what the engine opens, and
//! what happens to it after.
//!
//! The engine runs a request for a live session through its one loop, and a
//! call ends when the provider has opened one: until then a failure is
//! retried or falls back as that of any call. The session has two halves,
//! because audio goes in and words come out at the same time: [`Hearing`]
//! and [`Said`]. Both must be used at the same time, because the audio is
//! sent while [`Said::next`] waits.
//!
//! # One session over several
//!
//! The audio since the last phrase whose words are complete is kept, at most
//! 30 seconds of it. When the provider's session breaks, the request goes
//! through the chain again and the session that opens is sent that audio
//! first, so that no words are lost. The same happens shortly before the
//! longest a provider allows ([`LiveSession::lasts`]), at a moment nobody
//! speaks when there is one.
//!
//! Settled words cannot be taken back. A phrase of which some were given and
//! that goes on in another session is given as words that may change from
//! then on, and whole once it is over. Of a phrase longer than what is kept
//! some words may be missing where the sessions meet.
//!
//! Three breaks in a row without a complete phrase end it all, and so does a
//! break after the last audio. A target that broke is asked again first, and
//! passed over after its second break, or after it stopped answering, unless
//! there is no other.
//!
//! # What health hears
//!
//! Health hears of each provider's session when it is over: an answer when
//! it ended well or its client left, a failure when it broke. The `latency`
//! strategy gets the time to the open session, kept apart from the times of
//! other calls.
//!
//! A provider can stay connected and stop answering. For one that says when
//! it was last heard from
//! ([`LiveEvents::heard_from`](crate::speech::LiveEvents::heard_from)) the
//! session breaks once it was sent speech and said nothing for
//! `idle_timeout_ms`.

mod carry;
mod kept;
mod leg;
mod phrasing;
mod stays;

use std::fmt;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use tokio::sync::mpsc;

use self::carry::Carry;
use self::kept::Step;
pub use self::stays::Stay;
use self::stays::{Stays, plays};
use super::call::{Call, Calling, Ready, Request};
use super::chain::{Chain, GatewaySettings, Steps, Written};
use super::engine::Run;
use super::limits::check_live;
use super::select::Timing;
use super::time::Jitter;
use super::trace::{ChainError, Routed};
use crate::config::ChainKind;
use crate::speech::{ErrorKind, LiveEvent, LiveRequest, LiveSession, ProviderError, SttProvider};

/// How many steps of the client, and how many events, may wait.
const WAITING: usize = 16;

const SESSION_OVER: &str = "the live session is over";

/// The two halves of a session, as [`Chain::live`] gives them.
pub type Live<'c> = (Hearing, Said<'c>);

impl Chain {
    /// Opens a live session with the first target of the chain that can.
    /// The request goes through the chain as
    /// [`transcribe`](Self::transcribe) takes it, with the same errors;
    /// [`Routed::latency`] is the time until the session was open. A target
    /// whose provider has no live sessions refuses with
    /// `UnsupportedCapability`.
    ///
    /// # Errors
    ///
    /// As [`transcribe`](Self::transcribe).
    pub async fn live<'c>(
        &'c self,
        request: LiveRequest,
        jitter: &'c dyn Jitter,
    ) -> Result<Routed<Live<'c>>, ChainError> {
        let Steps::Stt(steps) = &self.steps else {
            return Err(self.wrong_kind(ChainKind::Stt));
        };
        let asked = Open(request);
        let routed = Run::new(self, jitter, &asked).through(steps).await?;
        let Open(request) = asked;
        let rate = request.sample_rate;
        let stays = Arc::new(Stays::at(rate));
        stays.opened(&routed.target, routed.attempts.clone(), false);
        let session = routed.value;
        stays.named(session.events.provider_requests());
        let finds_pauses = session.finds_pauses;
        let (step, steps) = mpsc::channel(WAITING);
        let (word, words) = mpsc::channel(WAITING);
        let known = Arc::clone(&stays);
        let carry = Carry::of(self, jitter, request, finds_pauses, steps, word, known);
        let said = Said {
            words,
            carrying: Some(Box::pin(carry.run(routed.target.clone(), session))),
            over: Ok(()),
            stays,
            moved: None,
        };
        let hearing = Hearing {
            steps: step,
            rate,
            finds_pauses,
            bytes: 0,
        };
        Ok(Routed {
            value: (hearing, said),
            target: routed.target,
            attempts: routed.attempts,
            latency: routed.latency,
        })
    }
}

/// A request for a live session.
struct Open(LiveRequest);

impl Request<Arc<dyn SttProvider>, LiveSession> for Open {
    fn for_target<'r>(
        &'r self,
        target: &Written<Arc<dyn SttProvider>>,
        settings: &'r GatewaySettings,
    ) -> Result<Ready<'r, Arc<dyn SttProvider>, LiveSession>, ProviderError> {
        check_live(&target.limits, &self.0, &settings.language)?;
        Ok(Arc::new(Opening(&self.0)))
    }

    fn timing(&self) -> Timing {
        Timing::Opening
    }
}

/// The request, which is the same for every target.
struct Opening<'r>(&'r LiveRequest);

impl Call<Arc<dyn SttProvider>, LiveSession> for Opening<'_> {
    fn call<'a>(
        &self,
        provider: &'a Arc<dyn SttProvider>,
        model: &str,
    ) -> Calling<'a, LiveSession> {
        provider.live(LiveRequest {
            model: model.to_owned(),
            ..self.0.clone()
        })
    }
}

/// The half of a session that takes the audio.
///
/// Each method waits while the provider takes no more, and returns a
/// [`ProviderError`] when the session is over; [`Said::next`] then says why.
pub struct Hearing {
    steps: mpsc::Sender<Step>,
    /// The rate of the client's audio, in Hz.
    rate: u32,
    finds_pauses: bool,
    /// The client's audio so far.
    bytes: u64,
}

impl fmt::Debug for Hearing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Hearing")
            .field("rate", &self.rate)
            .field("heard", &self.heard())
            .finish_non_exhaustive()
    }
}

impl Hearing {
    /// Whether the provider ends phrases at pauses, as
    /// [`LiveSession::finds_pauses`] says. It stays so to the end, whoever
    /// goes on.
    #[must_use]
    pub fn finds_pauses(&self) -> bool {
        self.finds_pauses
    }

    /// Sends `audio`, whole samples of mono PCM, signed 16-bit little-endian,
    /// at the rate of the request.
    ///
    /// # Errors
    ///
    /// See the type.
    pub async fn audio(&mut self, audio: Bytes) -> Result<(), ProviderError> {
        let bytes = u64::try_from(audio.len()).unwrap_or(u64::MAX);
        self.bytes = self.bytes.saturating_add(bytes);
        self.step(Step::Audio(audio)).await
    }

    /// Ends the phrase here, as [`LiveInput::commit`](crate::speech::LiveInput::commit)
    /// says.
    ///
    /// # Errors
    ///
    /// See the type.
    pub async fn commit(&mut self) -> Result<(), ProviderError> {
        self.step(Step::Commit).await
    }

    /// Keeps the session open without audio, as
    /// [`LiveInput::keep_open`](crate::speech::LiveInput::keep_open) says.
    ///
    /// # Errors
    ///
    /// See the type.
    pub async fn keep_open(&mut self) -> Result<(), ProviderError> {
        self.step(Step::KeepOpen).await
    }

    /// Says that no more audio comes, as
    /// [`LiveInput::finish`](crate::speech::LiveInput::finish) says.
    ///
    /// # Errors
    ///
    /// See the type.
    pub async fn finish(&mut self) -> Result<(), ProviderError> {
        self.step(Step::Finish).await
    }

    /// How long the client's audio so far plays.
    #[must_use]
    pub fn heard(&self) -> Duration {
        plays(self.bytes, self.rate)
    }

    async fn step(&mut self, step: Step) -> Result<(), ProviderError> {
        let sent = self.steps.send(step).await;
        sent.map_err(|_| ProviderError::new(ErrorKind::Transport, SESSION_OVER))
    }
}

/// What the other side passes on, in order.
enum Told {
    Event(LiveEvent),
    /// Another target goes on.
    Moved(Stay),
}

type Carrying<'c> = Pin<Box<dyn Future<Output = Result<(), ProviderError>> + Send + 'c>>;

/// The half of a session that gives the words. Dropping it ends the session.
pub struct Said<'c> {
    words: mpsc::Receiver<Told>,
    /// What passes audio and words on, until it is done.
    carrying: Option<Carrying<'c>>,
    /// How it ended.
    over: Result<(), ProviderError>,
    stays: Arc<Stays>,
    /// The target that went on last, until the caller knows of it.
    moved: Option<Stay>,
}

impl fmt::Debug for Said<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Said")
            .field("stays", &self.stays)
            .finish_non_exhaustive()
    }
}

impl Said<'_> {
    /// What the provider says next, as
    /// [`LiveEvents::next`](crate::speech::LiveEvents::next) says; the future
    /// may be dropped and called again. Audio is passed on only while it
    /// waits.
    ///
    /// # Errors
    ///
    /// Returns the [`ProviderError`] that broke the session, once no other
    /// goes on. Nothing follows it.
    pub async fn next(&mut self) -> Result<Option<LiveEvent>, ProviderError> {
        loop {
            let told = match &mut self.carrying {
                Some(carrying) => tokio::select! {
                    biased;
                    Some(told) = self.words.recv() => told,
                    over = carrying => {
                        self.over = over;
                        self.carrying = None;
                        continue;
                    }
                },
                // What was said just before the end.
                None => match self.words.try_recv() {
                    Ok(told) => told,
                    Err(_) => return self.over.clone().map(|()| None),
                },
            };
            match told {
                Told::Event(event) => return Ok(Some(event)),
                Told::Moved(stay) => self.moved = Some(stay),
            }
        }
    }

    /// The target that goes on with the session, once for each time another
    /// one does. It is known when its first event comes.
    #[must_use]
    pub fn moved(&mut self) -> Option<Stay> {
        self.moved.take()
    }

    /// Who heard the session so far, in order.
    #[must_use]
    pub fn stays(&self) -> Vec<Stay> {
        self.stays.all()
    }
}
