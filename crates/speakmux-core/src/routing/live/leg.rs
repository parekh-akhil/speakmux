//! One session with one provider: the client's steps go in and the words
//! come out, until all is said, the session breaks or it is due to be
//! followed by another.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until, timeout};

use super::Told;
use super::kept::{Kept, Step};
use super::phrasing::Phrasing;
use super::stays::Stays;
use crate::routing::health::HealthTracker;
use crate::routing::loudness::Loudness;
use crate::routing::target::TargetId;
use crate::speech::{
    ErrorKind, LiveEvent, LiveEvents, LiveInput, LiveSession, Phrase, ProviderError, Resampler,
};

/// How often a session is looked at while its provider says nothing.
const LOOK: Duration = Duration::from_millis(500);

/// How long a provider whose connection is lost may take to say why.
const WHY: Duration = Duration::from_secs(2);

/// How long before the end of a session a pause is looked for, at most.
const LOOKING: Duration = Duration::from_secs(90);

/// How long the goodbye to a session that is followed by another may take.
const GOODBYE: Duration = Duration::from_secs(1);

const SILENT: &str = "the provider stopped answering while someone was speaking";
const BY_ITSELF: &str = "the session ended by itself";

/// How a session ended.
pub(super) enum Turn {
    /// All is said.
    Over,
    /// It is close to the longest its provider allows.
    Due,
    /// It broke.
    Broke(ProviderError),
}

/// What a session shares with those before and after it.
pub(super) struct Shared {
    pub(super) memory: Mutex<Memory>,
    pub(super) words: mpsc::Sender<Told>,
    pub(super) stays: Arc<Stays>,
    /// How long a provider may say nothing while someone speaks.
    pub(super) idle: Duration,
    /// The silence that ends a phrase, when a provider ends it.
    pub(super) silence: Duration,
    /// The rate of the client's audio, in Hz.
    pub(super) rate: u32,
}

/// What is not settled yet.
pub(super) struct Memory {
    pub(super) kept: Kept,
    pub(super) phrasing: Phrasing,
    /// Where in the audio the provider has been sent.
    sent: u64,
}

impl Memory {
    pub(super) fn at(rate: u32) -> Self {
        Self {
            kept: Kept::at(rate),
            phrasing: Phrasing::default(),
            sent: 0,
        }
    }

    /// Whether nothing waits for words, so that another session can take
    /// over without anybody noticing.
    pub(super) fn is_calm(&self) -> bool {
        !self.phrasing.is_under_way() && self.kept.is_quiet()
    }

    /// Lets go of the audio of `phrase`, which is over. Without the times of
    /// its words it ended no later than `silence` ago.
    fn let_go(&mut self, phrase: &Phrase, silence: Duration) {
        if phrase.committed {
            self.kept.answered();
            return;
        }
        let place = match phrase.words.last() {
            Some(last) => self.kept.place(last.end).min(self.sent),
            None => self.sent.saturating_sub(self.kept.bytes(silence)),
        };
        self.kept.ended(place);
    }
}

impl Shared {
    pub(super) fn memory(&self) -> MutexGuard<'_, Memory> {
        self.memory.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the client is told of `event`.
    fn heard(&self, event: LiveEvent) -> Option<LiveEvent> {
        let mut memory = self.memory();
        let sent = memory.sent;
        let told = memory.phrasing.heard(event, sent);
        if let Some(LiveEvent::Phrase(phrase)) = &told {
            memory.let_go(phrase, self.silence);
        }
        told
    }
}

/// Tells health how a session went, once.
struct Watch {
    health: Arc<HealthTracker>,
    target: TargetId,
    began: Instant,
    over: AtomicBool,
}

impl Watch {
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

/// An open session.
pub(super) struct Leg {
    watch: Watch,
    session: LiveSession,
}

/// The side of a session that takes the audio.
struct Ears<'l> {
    input: Box<dyn LiveInput>,
    resampler: Option<Resampler>,
    /// The speech the provider was sent and has not answered.
    speech: &'l Loudness,
    shared: &'l Shared,
}

impl Leg {
    pub(super) fn of(target: TargetId, health: Arc<HealthTracker>, session: LiveSession) -> Self {
        Self {
            watch: Watch {
                health,
                target,
                began: Instant::now(),
                over: AtomicBool::new(false),
            },
            session,
        }
    }

    /// Goes on with what `shared` keeps, then with `steps`. Also says
    /// whether a phrase was completed.
    pub(super) async fn run(
        self,
        shared: &Shared,
        steps: &mut mpsc::Receiver<Step>,
    ) -> (Turn, bool) {
        let Self { watch, session } = self;
        let speech = Loudness::at(shared.rate);
        let mut ears = Ears {
            input: session.input,
            resampler: Resampler::new(shared.rate, session.sample_rate),
            speech: &speech,
            shared,
        };
        let mut said = Said {
            events: session.events,
            due: session.lasts.map(|lasts| Due::of(watch.began, lasts)),
            speech: &speech,
            shared,
            phrases: false,
        };
        let turn = both(ears.listen(steps), said.tell()).await;
        match &turn {
            Turn::Broke(error) => watch.broke(error),
            Turn::Due => {
                let _ = timeout(GOODBYE, ears.input.finish()).await;
            }
            Turn::Over => {}
        }
        (turn, said.phrases)
    }
}

/// Runs both sides of a session until `telling` ends.
async fn both(
    listening: impl Future<Output = Result<(), ProviderError>>,
    telling: impl Future<Output = Turn>,
) -> Turn {
    let mut listening = std::pin::pin!(listening);
    let mut telling = std::pin::pin!(telling);
    let listened = tokio::select! {
        biased;
        turn = &mut telling => return turn,
        listened = &mut listening => listened,
    };
    match listened {
        // The last words are still to come.
        Ok(()) => telling.await,
        // Why the connection was lost, when the provider says so.
        Err(lost) => match timeout(WHY, telling).await {
            Ok(Turn::Broke(error)) => Turn::Broke(error),
            Ok(Turn::Over | Turn::Due) | Err(_) => Turn::Broke(lost),
        },
    }
}

impl Ears<'_> {
    /// Sends what is kept and what comes, until no more audio comes.
    async fn listen(&mut self, steps: &mut mpsc::Receiver<Step>) -> Result<(), ProviderError> {
        let (again, finished) = {
            let mut memory = self.shared.memory();
            memory.sent = memory.kept.start();
            (memory.kept.steps(), memory.kept.is_finished())
        };
        for step in again {
            self.take(step).await?;
        }
        if finished {
            return self.take(Step::Finish).await;
        }
        loop {
            let Some(step) = steps.recv().await else {
                // The client is gone, and the words come out until the other
                // half is dropped too.
                return std::future::pending().await;
            };
            // Kept before it is sent, so that it is not lost with the
            // session.
            {
                let mut memory = self.shared.memory();
                memory.kept.push(&step);
                memory.kept.trim();
            }
            let last = step == Step::Finish;
            self.take(step).await?;
            if last {
                return Ok(());
            }
        }
    }

    async fn take(&mut self, step: Step) -> Result<(), ProviderError> {
        match step {
            Step::Audio(audio) => {
                self.speech.sent(&audio);
                self.shared.stays.sent(audio.len());
                self.shared.memory().sent += u64::try_from(audio.len()).unwrap_or(0);
                let audio = match &mut self.resampler {
                    Some(resampler) => resampler.push(&audio),
                    None => audio,
                };
                self.send(audio).await
            }
            Step::Commit => self.input.commit().await,
            Step::KeepOpen => self.input.keep_open().await,
            Step::Finish => {
                if let Some(resampler) = &mut self.resampler {
                    let rest = resampler.end();
                    self.send(rest).await?;
                }
                self.input.finish().await
            }
        }
    }

    async fn send(&mut self, audio: bytes::Bytes) -> Result<(), ProviderError> {
        if audio.is_empty() {
            return Ok(());
        }
        self.input.audio(audio).await
    }
}

/// When a session is to be followed by another.
struct Due {
    /// From then on at the first moment nobody speaks.
    from: Instant,
    /// Then in any case.
    latest: Instant,
}

impl Due {
    /// For a session that began at `began` and that its provider ends after
    /// `lasts`.
    fn of(began: Instant, lasts: Duration) -> Self {
        Self {
            from: began + lasts.saturating_sub((lasts / 10).min(LOOKING)),
            latest: began + lasts.saturating_sub(lasts / 60),
        }
    }
}

/// The side of a session that gives the words.
struct Said<'l> {
    events: Box<dyn LiveEvents>,
    due: Option<Due>,
    speech: &'l Loudness,
    shared: &'l Shared,
    phrases: bool,
}

impl Said<'_> {
    async fn tell(&mut self) -> Turn {
        loop {
            self.shared.stays.named(self.events.provider_requests());
            let look = Instant::now() + LOOK;
            let said = tokio::select! {
                biased;
                said = self.events.next() => Some(said),
                () = sleep_until(look) => None,
            };
            match said {
                Some(Ok(Some(event))) => {
                    self.phrases |= matches!(event, LiveEvent::Phrase(_));
                    if let Some(event) = self.shared.heard(event) {
                        // Nobody hears it once the client is gone.
                        let _ = self.shared.words.send(Told::Event(event)).await;
                    }
                }
                Some(Ok(None)) if self.shared.memory().kept.is_finished() => return Turn::Over,
                Some(Ok(None)) => {
                    return Turn::Broke(ProviderError::new(ErrorKind::Upstream, BY_ITSELF));
                }
                Some(Err(error)) => return Turn::Broke(error),
                None if self.is_silent() => {
                    return Turn::Broke(ProviderError::new(ErrorKind::Timeout, SILENT));
                }
                None => {}
            }
            if self.is_due() {
                return Turn::Due;
            }
        }
    }

    /// Whether the provider left speech unanswered for too long.
    fn is_silent(&self) -> bool {
        let heard_from = self.events.heard_from();
        heard_from.is_some_and(|then| self.speech.unanswered_for(then) >= self.shared.idle)
    }

    fn is_due(&self) -> bool {
        let Some(due) = &self.due else { return false };
        let now = Instant::now();
        if now < due.from {
            return false;
        }
        let memory = self.shared.memory();
        !memory.kept.is_finished() && (now >= due.latest || memory.is_calm())
    }
}
