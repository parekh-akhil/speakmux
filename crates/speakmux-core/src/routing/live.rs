//! Transcription of speech while it is spoken: what the engine opens, and
//! what happens to it after.
//!
//! The engine runs a request for a live session through its one loop, and a
//! call ends when the provider has opened one: until then a failure is
//! retried or falls back as that of any call. The open session is the commit
//! point. From then on the speech belongs to that target, and the session
//! has two halves, because audio goes in and words come out at the same
//! time: [`Hearing`] and [`Said`].
//!
//! Health hears of the session when it is over: an answer when it ended well
//! or its client left, a failure when it broke. The `latency` strategy gets
//! the time to the open session, kept apart from the times of other calls.
//!
//! A provider can stay connected and stop answering. For one that says when
//! it was last heard from ([`LiveEvents::heard_from`]) the session breaks
//! once it was sent speech and said nothing for `idle_timeout_ms`.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bytes::Bytes;
use tokio::time::{Instant, sleep_until};

use super::call::{Call, Calling, Ready, Request};
use super::chain::{Chain, GatewaySettings, Steps, Written};
use super::engine::Run;
use super::health::HealthTracker;
use super::limits::check_live;
use super::loudness::Loudness;
use super::select::Timing;
use super::target::TargetId;
use super::time::Jitter;
use super::trace::{ChainError, Routed};
use crate::config::ChainKind;
use crate::speech::{
    ErrorKind, LiveEvent, LiveEvents, LiveInput, LiveRequest, LiveSession, ProviderError,
    Resampler, SttProvider,
};

/// How often a silent provider is looked at.
const LOOK: Duration = Duration::from_millis(500);

const SILENT: &str = "the provider stopped answering while someone was speaking";

/// The bytes of one sample.
const SAMPLE: usize = 2;

/// The two halves of a session, as [`Chain::live`] gives them.
pub type Live = (Hearing, Said);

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
    pub async fn live(
        &self,
        request: LiveRequest,
        jitter: &dyn Jitter,
    ) -> Result<Routed<Live>, ChainError> {
        let Steps::Stt(steps) = &self.steps else {
            return Err(self.wrong_kind(ChainKind::Stt));
        };
        let rate = request.sample_rate;
        let routed = Run::new(self, jitter, &Open(request))
            .through(steps)
            .await?;
        let watch = Arc::new(Watch {
            health: Arc::clone(&self.health),
            target: routed.target.clone(),
            began: Instant::now(),
            over: AtomicBool::new(false),
            speech: Loudness::at(rate),
        });
        let LiveSession {
            sample_rate,
            finds_pauses,
            input,
            events,
        } = routed.value;
        let hearing = Hearing {
            input,
            resampler: Resampler::new(rate, sample_rate),
            rate,
            finds_pauses,
            bytes: 0,
            watch: Arc::clone(&watch),
        };
        Ok(Routed {
            value: (
                hearing,
                Said {
                    events,
                    watch,
                    idle: self.settings.streaming.idle_timeout(),
                },
            ),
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

/// What both halves need of the chain after the commit point.
struct Watch {
    health: Arc<HealthTracker>,
    target: TargetId,
    began: Instant,
    /// Whether health was told how the session went.
    over: AtomicBool,
    /// The speech the provider was sent and has not answered.
    speech: Loudness,
}

impl Watch {
    /// Tells health that the session broke, once.
    fn broke(&self, error: &ProviderError) {
        if !self.over.swap(true, Ordering::Relaxed) {
            self.health
                .record_failure(&self.target, error, self.began, Instant::now());
        }
    }
}

/// A session that ends without a break, also because its client left, says
/// that its target answered.
impl Drop for Watch {
    fn drop(&mut self) {
        if !*self.over.get_mut() {
            self.health
                .record_success(&self.target, self.began, Instant::now());
        }
    }
}

/// The half of a session that takes the audio.
pub struct Hearing {
    input: Box<dyn LiveInput>,
    resampler: Option<Resampler>,
    /// The rate of the client's audio, in Hz.
    rate: u32,
    finds_pauses: bool,
    /// The client's audio so far.
    bytes: u64,
    watch: Arc<Watch>,
}

impl fmt::Debug for Hearing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Hearing")
            .field("target", &self.watch.target)
            .field("rate", &self.rate)
            .field("heard", &self.heard())
            .finish_non_exhaustive()
    }
}

impl Hearing {
    /// Whether the provider ends phrases at pauses, as
    /// [`LiveSession::finds_pauses`] says.
    #[must_use]
    pub fn finds_pauses(&self) -> bool {
        self.finds_pauses
    }

    /// Sends `audio`, whole samples of mono PCM, signed 16-bit little-endian,
    /// at the rate of the request.
    ///
    /// # Errors
    ///
    /// The [`ProviderError`] of a connection that is lost, which
    /// [`Said::next`] tells health of when it finds the same. That is so for
    /// every method.
    pub async fn audio(&mut self, audio: Bytes) -> Result<(), ProviderError> {
        self.bytes = self
            .bytes
            .saturating_add(u64::try_from(audio.len()).unwrap_or(u64::MAX));
        self.watch.speech.sent(&audio);
        let audio = match &mut self.resampler {
            Some(resampler) => resampler.push(&audio),
            None => audio,
        };
        self.send(audio).await
    }

    /// Ends the phrase here, as [`LiveInput::commit`] says.
    ///
    /// # Errors
    ///
    /// See [`audio`](Self::audio).
    pub async fn commit(&mut self) -> Result<(), ProviderError> {
        self.input.commit().await
    }

    /// Keeps the session open without audio, as [`LiveInput::keep_open`]
    /// says.
    ///
    /// # Errors
    ///
    /// See [`audio`](Self::audio).
    pub async fn keep_open(&mut self) -> Result<(), ProviderError> {
        self.input.keep_open().await
    }

    /// Says that no more audio comes, as [`LiveInput::finish`] says.
    ///
    /// # Errors
    ///
    /// See [`audio`](Self::audio).
    pub async fn finish(&mut self) -> Result<(), ProviderError> {
        if let Some(resampler) = &mut self.resampler {
            let rest = resampler.end();
            self.send(rest).await?;
        }
        self.input.finish().await
    }

    /// How long the audio sent so far plays.
    #[must_use]
    pub fn heard(&self) -> Duration {
        let samples = self.bytes / u64::try_from(SAMPLE).unwrap_or(2);
        let rate = u64::from(self.rate.max(1));
        Duration::from_secs(samples / rate)
            + Duration::from_nanos(samples % rate * 1_000_000_000 / rate)
    }

    async fn send(&mut self, audio: Bytes) -> Result<(), ProviderError> {
        if audio.is_empty() {
            return Ok(());
        }
        self.input.audio(audio).await
    }
}

/// The half of a session that gives the words. Dropping it ends the session.
pub struct Said {
    events: Box<dyn LiveEvents>,
    watch: Arc<Watch>,
    /// How long the provider may say nothing while someone speaks.
    idle: Duration,
}

impl fmt::Debug for Said {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Said")
            .field("target", &self.watch.target)
            .finish_non_exhaustive()
    }
}

impl Said {
    /// What the provider says next, as [`LiveEvents::next`] says; the future
    /// may be dropped and called again.
    ///
    /// # Errors
    ///
    /// Returns the [`ProviderError`] that broke the session, of which health
    /// is told. Nothing follows it.
    pub async fn next(&mut self) -> Result<Option<LiveEvent>, ProviderError> {
        loop {
            let look = Instant::now() + LOOK;
            tokio::select! {
                biased;
                said = self.events.next() => {
                    return said.inspect_err(|error| self.watch.broke(error));
                }
                () = sleep_until(look) => {
                    let Some(heard_from) = self.events.heard_from() else {
                        continue;
                    };
                    if self.watch.speech.unanswered_for(heard_from) >= self.idle {
                        let error = ProviderError::new(ErrorKind::Timeout, SILENT);
                        self.watch.broke(&error);
                        return Err(error);
                    }
                }
            }
        }
    }

    /// The ids the provider gave the session so far, as
    /// [`Transcript::provider_requests`](crate::speech::Transcript::provider_requests)
    /// says.
    #[must_use]
    pub fn provider_requests(&self) -> Vec<String> {
        self.events.provider_requests()
    }
}
