//! Speech that is sent on while it is made: what the engine opens, and what
//! happens to it after its first sound.
//!
//! The engine runs a request for streamed speech through its one loop. The
//! call it makes to a target ends at the first sound ([`Open`]): until then a
//! failure is retried or falls back as that of any call. The first sound is
//! the commit point. From then on the speech belongs to that target, because
//! another would start the text again in another voice, and
//! [`StreamedSpeech`] gives the rest:
//!
//! - The longest wait for the next piece is `[streaming] idle_timeout_ms`.
//!   There is no limit on the whole.
//! - Text over the target's `max_chars` is spoken in the pieces
//!   [`spoken`] gives, one call after the other, in the voice found for the
//!   target. A call that fails before its first sound is made again as the
//!   retry policy says, within that same wait.
//! - Anything else that goes wrong breaks the speech: the error is given
//!   once and nothing follows.
//!
//! Health hears of the speech when it is over: an answer when it ended well
//! or its reader left, a failure when it broke. Told at the first sound, an
//! answer would clear the count of failures each time, and a target that
//! breaks every time would never be set aside. The `latency` strategy gets
//! the time to the first sound, kept apart from the times of whole answers
//! ([`Timing`]).

use std::collections::VecDeque;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use tokio::time::Instant;

use super::call::{Call, Calling, Ready, Request, Synthesize};
use super::chain::{Chain, GatewaySettings, Written};
use super::health::HealthTracker;
use super::limits::{Spoken, spoken};
use super::retry::RetryPolicy;
use super::select::Timing;
use super::target::TargetId;
use super::time::Jitter;
use super::trace::{Attempt, ChainError, Routed};
use crate::speech::{
    AudioFormat, AudioSource, ErrorKind, ProviderError, SpeechStream, Stitch, Tokens, TtsField,
    TtsProvider, TtsRequest,
};

const SILENT: &str = "the provider sent no more audio in time";

impl Chain {
    /// Synthesizes speech with the first target of the chain that begins to
    /// answer, and gives it as it is made. Until the first sound the request
    /// goes through the chain as [`synthesize`](Self::synthesize) takes it,
    /// with the same errors; [`Routed::latency`] is the time from the start
    /// of the call to the first sound.
    ///
    /// `jitter` also gives the random part of the retry waits after the
    /// first sound, so the speech keeps it.
    ///
    /// # Errors
    ///
    /// As [`synthesize`](Self::synthesize).
    pub async fn stream(
        &self,
        request: TtsRequest,
        jitter: Arc<dyn Jitter>,
    ) -> Result<Routed<StreamedSpeech>, ChainError> {
        let routed = self.open(request, jitter.as_ref()).await?;
        let Routed {
            value: opened,
            target,
            attempts,
            latency,
        } = routed;
        let watch = Watch {
            health: Arc::clone(&self.health),
            target: target.clone(),
            retry: self.retry,
            idle: self.settings.streaming.idle_timeout(),
            jitter,
        };
        Ok(Routed {
            value: StreamedSpeech::new(opened, watch),
            target,
            attempts,
            latency,
        })
    }
}

/// A request for speech that is sent on as it is made.
pub(super) struct Open(pub(super) Synthesize);

impl Request<Arc<dyn TtsProvider>, Opened> for Open {
    fn for_target<'r>(
        &'r self,
        target: &Written<Arc<dyn TtsProvider>>,
        settings: &'r GatewaySettings,
    ) -> Result<Ready<'r, Arc<dyn TtsProvider>, Opened>, ProviderError> {
        let voice = self.0.voice_for(target, settings)?;
        let request = &self.0.0;
        let texts = match spoken(&target.limits, request, &settings.chunking)? {
            Spoken::Whole => vec![request.input.as_str()],
            Spoken::InPieces(texts) => texts,
        };
        Ok(Arc::new(Opening {
            request,
            voice,
            texts,
        }))
    }

    fn timing(&self) -> Timing {
        Timing::FirstSound
    }
}

/// What is opened at one target: `texts` in order, in `voice`.
struct Opening<'r> {
    request: &'r TtsRequest,
    voice: &'r str,
    texts: Vec<&'r str>,
}

impl Call<Arc<dyn TtsProvider>, Opened> for Opening<'_> {
    /// Opens the first text and waits for its first sound. The texts after
    /// it are kept with the provider, to be spoken after the commit point.
    fn call<'a>(&self, provider: &'a Arc<dyn TtsProvider>, model: &str) -> Calling<'a, Opened> {
        let speaker = Speaker {
            provider: Arc::clone(provider),
            request: TtsRequest {
                model: model.to_owned(),
                input: String::new(),
                voice: self.voice.to_owned(),
                language: self.request.language.clone(),
                format: self.request.format,
                speed: self.request.speed,
                instructions: self.request.instructions.clone(),
            },
        };
        let mut texts: VecDeque<String> = self.texts.iter().map(|&text| text.to_owned()).collect();
        Box::pin(async move {
            let text = texts.pop_front().unwrap_or_default();
            let mut part = speaker.speak(text).await?;
            let mut stitch = Stitch::new(part.format);
            let first = part.first_sound(&mut stitch).await?;
            Ok(Opened {
                speaker,
                texts,
                stitch,
                part,
                first,
            })
        })
    }
}

/// A provider with everything of a request but its text.
struct Speaker {
    provider: Arc<dyn TtsProvider>,
    request: TtsRequest,
}

/// The answer to one call, under way.
struct Part {
    began: Instant,
    format: AudioFormat,
    ignored: Vec<TtsField>,
    provider_requests: Vec<String>,
    as_made: bool,
    audio: Box<dyn AudioSource>,
    /// Whether the source has given its end.
    over: bool,
}

impl Speaker {
    /// Calls the provider for `text`.
    async fn speak(&self, text: String) -> Result<Part, ProviderError> {
        let began = Instant::now();
        let request = TtsRequest {
            input: text,
            ..self.request.clone()
        };
        let SpeechStream {
            format,
            ignored,
            provider_requests,
            as_made,
            audio,
        } = self.provider.stream(request).await?;
        Ok(Part {
            began,
            format,
            ignored,
            provider_requests,
            as_made,
            audio,
            over: false,
        })
    }
}

impl Part {
    /// Waits for the first audio of the answer that can be sent on.
    async fn first_sound(&mut self, stitch: &mut Stitch) -> Result<Bytes, ProviderError> {
        stitch.begin(self.format)?;
        loop {
            // An answer that ends without a sound is an error of the stitch.
            if let Some(first) = self.next(stitch).await? {
                return Ok(first);
            }
        }
    }

    /// The next audio of the answer that can be sent on; `None` when what
    /// arrived completes none, or at the end, which sets `over`.
    async fn next(&mut self, stitch: &mut Stitch) -> Result<Option<Bytes>, ProviderError> {
        match self.audio.next().await? {
            Some(bytes) => stitch.push(bytes),
            None => {
                self.over = true;
                stitch.end()
            }
        }
    }
}

/// Speech whose first sound has arrived.
pub(super) struct Opened {
    speaker: Speaker,
    texts: VecDeque<String>,
    stitch: Stitch,
    part: Part,
    first: Bytes,
}

/// What the speech needs of its chain after the commit point.
struct Watch {
    health: Arc<HealthTracker>,
    target: TargetId,
    retry: RetryPolicy,
    idle: Duration,
    jitter: Arc<dyn Jitter>,
}

/// How far the speech is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Standing {
    UnderWay,
    /// It ended well, or broke: health was told.
    Over,
}

/// Speech that is sent on as it is made, from the target that gave its first
/// sound. Dropping it ends the call to the provider.
pub struct StreamedSpeech {
    watch: Watch,
    speaker: Speaker,
    /// The texts not yet spoken.
    texts: VecDeque<String>,
    stitch: Stitch,
    part: Part,
    first: Option<Bytes>,
    standing: Standing,
    /// Whether all of the speech was given.
    complete: bool,
    /// The tokens of each answer that ended.
    tokens: Vec<Option<Tokens>>,
    provider_requests: Vec<String>,
    later: Vec<Attempt>,
}

impl fmt::Debug for StreamedSpeech {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StreamedSpeech")
            .field("target", &self.watch.target)
            .field("format", &self.part.format)
            .field("texts_left", &self.texts.len())
            .finish_non_exhaustive()
    }
}

impl StreamedSpeech {
    fn new(opened: Opened, watch: Watch) -> Self {
        let Opened {
            speaker,
            texts,
            stitch,
            part,
            first,
        } = opened;
        Self {
            watch,
            speaker,
            texts,
            stitch,
            provider_requests: part.provider_requests.clone(),
            part,
            first: Some(first),
            standing: Standing::UnderWay,
            complete: false,
            tokens: Vec::new(),
            later: Vec::new(),
        }
    }

    /// How the audio is encoded.
    #[must_use]
    pub fn format(&self) -> AudioFormat {
        self.part.format
    }

    /// The fields of the request the target was not sent, as
    /// [`Speech::ignored`](crate::speech::Speech::ignored) says.
    #[must_use]
    pub fn ignored(&self) -> &[TtsField] {
        &self.part.ignored
    }

    /// Whether the provider sends the audio while it makes it; otherwise the
    /// answers were whole, one for each piece of the text.
    #[must_use]
    pub fn as_made(&self) -> bool {
        self.part.as_made
    }

    /// The next audio, never empty; the first is there at once. `None` once
    /// the speech is complete, and after an error.
    ///
    /// # Errors
    ///
    /// Returns the [`ProviderError`] that broke the speech: what was given
    /// before it is not all of it. Of kind `Timeout` when no audio came
    /// within `[streaming] idle_timeout_ms`.
    pub async fn next(&mut self) -> Result<Option<Bytes>, ProviderError> {
        if let Some(first) = self.first.take() {
            return Ok(Some(first));
        }
        if self.standing == Standing::Over {
            return Ok(None);
        }
        let end = Instant::now() + self.watch.idle;
        let given = match tokio::time::timeout_at(end, self.advance(end)).await {
            Ok(given) => given,
            Err(_) => Err(Break::Source(ProviderError::new(
                ErrorKind::Timeout,
                SILENT,
            ))),
        };
        match given {
            Ok(Some(audio)) => Ok(Some(audio)),
            Ok(None) => {
                self.complete = true;
                self.ended_well();
                Ok(None)
            }
            Err(broke) => {
                self.standing = Standing::Over;
                let error = match broke {
                    Break::Source(error) => {
                        self.failed(&error, self.part.began);
                        error
                    }
                    Break::Told(error) => error,
                };
                Err(error)
            }
        }
    }

    /// The tokens the provider counted for the whole speech, when it counts
    /// them; `None` until the speech is complete.
    #[must_use]
    pub fn tokens(&self) -> Option<Tokens> {
        let tokens = self.tokens.iter().copied();
        self.complete.then(|| Tokens::total(tokens)).flatten()
    }

    /// The ids the provider gave the calls made so far, as
    /// [`Speech::provider_requests`](crate::speech::Speech::provider_requests)
    /// says.
    #[must_use]
    pub fn provider_requests(&self) -> &[String] {
        &self.provider_requests
    }

    /// The calls made after the commit point, in order: one for each later
    /// piece of the text and each retry, with the time to its first sound,
    /// and at the end the one that broke, with the time until it did.
    #[must_use]
    pub fn later_attempts(&self) -> &[Attempt] {
        &self.later
    }

    /// How long the audio given so far plays, in seconds; `None` for a
    /// compressed format.
    #[must_use]
    pub fn seconds(&self) -> Option<f64> {
        self.stitch.seconds()
    }

    /// The next audio of the answer under way, or the first of the next
    /// one, which must come before `end`.
    async fn advance(&mut self, end: Instant) -> Result<Option<Bytes>, Break> {
        loop {
            if self.part.over {
                self.tokens.push(self.part.audio.tokens());
                let Some(text) = self.texts.pop_front() else {
                    return Ok(None);
                };
                return self.next_part(&text, end).await.map(Some);
            }
            let given = self.part.next(&mut self.stitch).await;
            if let Some(audio) = given.map_err(Break::Source)? {
                return Ok(Some(audio));
            }
        }
    }

    /// Speaks the next `text` of the request and gives its first sound, with
    /// retries before `end`.
    async fn next_part(&mut self, text: &str, end: Instant) -> Result<Bytes, Break> {
        let mut made = 0_u32;
        loop {
            // Set first, so that a call cut by `end` is recorded from here.
            self.part.began = Instant::now();
            let error = match self.try_part(text).await {
                Ok(first) => return Ok(first),
                Err(error) => error,
            };
            self.failed(&error, self.part.began);
            made = made.saturating_add(1);
            let left = end.saturating_duration_since(Instant::now());
            let jitter = self.watch.jitter.as_ref();
            let Some(wait) = self.watch.retry.next_wait(made, &error, left, jitter) else {
                return Err(Break::Told(error));
            };
            tokio::time::sleep(wait).await;
        }
    }

    /// Makes one call for `text` and gives its first sound.
    async fn try_part(&mut self, text: &str) -> Result<Bytes, ProviderError> {
        let mut part = self.speaker.speak(text.to_owned()).await?;
        let first = part.first_sound(&mut self.stitch).await?;
        self.later.push(Attempt::answered(
            self.watch.target.clone(),
            part.began.elapsed(),
        ));
        self.provider_requests
            .extend(part.provider_requests.iter().cloned());
        self.part = part;
        Ok(first)
    }

    /// Records a call that began at `began` and failed with `error`.
    fn failed(&mut self, error: &ProviderError, began: Instant) {
        let now = Instant::now();
        let watch = &self.watch;
        watch
            .health
            .record_failure(&watch.target, error, began, now);
        self.later.push(Attempt::failed(
            watch.target.clone(),
            error.clone(),
            now.saturating_duration_since(began),
        ));
    }

    /// Tells health of an answer, once.
    fn ended_well(&mut self) {
        if self.standing == Standing::Over {
            return;
        }
        self.standing = Standing::Over;
        let watch = &self.watch;
        watch
            .health
            .record_success(&watch.target, self.part.began, Instant::now());
    }
}

/// A reader that leaves says nothing against the target, which had answered.
impl Drop for StreamedSpeech {
    fn drop(&mut self) {
        self.ended_well();
    }
}

/// Why no more audio comes.
enum Break {
    /// The answer under way failed.
    Source(ProviderError),
    /// The next answer never began, and its calls are recorded.
    Told(ProviderError),
}
