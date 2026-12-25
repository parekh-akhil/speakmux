//! A speech-to-text provider whose live sessions play a script, without a
//! server.

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use tokio::sync::watch;
use tokio::time::Instant;

use crate::speech::{
    ErrorKind, LiveEvent, LiveEvents, LiveInput, LiveRequest, LiveSession, Phrase, ProviderError,
    SttProvider, SttRequest, Transcript, Turns,
};

/// One thing a [`ScriptedLive`] does during a session, once the one before
/// it is done.
#[derive(Debug, Clone)]
pub enum Cue {
    /// It says this.
    Say(LiveEvent),
    /// It says nothing for this long.
    Wait(Duration),
    /// It waits until it has heard this many bytes of audio in all.
    Heard(usize),
    /// It waits until this many phrases were ended by the client in all.
    Commits(usize),
    /// It fails. As the first cue of a session, but for waits, the session
    /// does not open; later it breaks.
    Fail(ProviderError),
}

impl Cue {
    /// Words that may still change.
    #[must_use]
    pub fn partial(text: &str) -> Self {
        Self::Say(LiveEvent::Partial {
            text: text.to_owned(),
        })
    }

    /// Words that will not change.
    #[must_use]
    pub fn settled(text: &str) -> Self {
        Self::Say(LiveEvent::Settled {
            text: text.to_owned(),
        })
    }

    /// A phrase the provider ended.
    #[must_use]
    pub fn phrase(text: &str) -> Self {
        Self::Say(LiveEvent::Phrase(Phrase {
            text: text.to_owned(),
            ..Phrase::default()
        }))
    }

    /// A phrase the client ended.
    #[must_use]
    pub fn committed(text: &str) -> Self {
        Self::Say(LiveEvent::Phrase(Phrase {
            text: text.to_owned(),
            committed: true,
            ..Phrase::default()
        }))
    }

    /// A silence of `millis` milliseconds.
    #[must_use]
    pub fn wait(millis: u64) -> Self {
        Self::Wait(Duration::from_millis(millis))
    }

    /// A failure of `kind`.
    #[must_use]
    pub fn fail(kind: ErrorKind) -> Self {
        Self::Fail(ProviderError::new(kind, "scripted"))
    }
}

/// What a session was sent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sent {
    /// The audio, in one piece.
    pub audio: Vec<u8>,
    /// How many phrases the client ended.
    pub commits: usize,
    /// How often the session was kept open.
    pub kept_open: usize,
    /// Whether the end of the audio was said.
    pub finished: bool,
    /// Whether the session is over: its events were dropped.
    pub closed: bool,
}

/// A provider whose live sessions do what its script says, one list of cues
/// for each. After its last cue a session waits for the end of the audio and
/// ends. A session after the last list panics, except that a script made
/// with [`always`](Self::always) repeats.
pub struct ScriptedLive {
    sessions: Mutex<VecDeque<Vec<Cue>>>,
    repeats: Option<Vec<Cue>>,
    sample_rate: Option<u32>,
    watched: bool,
    pauseless: bool,
    lasts: Option<Duration>,
    requests: Mutex<Vec<LiveRequest>>,
    sent: Mutex<Vec<watch::Receiver<Sent>>>,
}

impl fmt::Debug for ScriptedLive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScriptedLive").finish_non_exhaustive()
    }
}

impl ScriptedLive {
    /// A provider whose first session does the first of `sessions`, and so
    /// on. It takes audio at the rate of the client.
    #[must_use]
    pub fn new(sessions: impl IntoIterator<Item = Vec<Cue>>) -> Self {
        Self {
            sessions: Mutex::new(sessions.into_iter().collect()),
            repeats: None,
            sample_rate: None,
            watched: false,
            pauseless: false,
            lasts: None,
            requests: Mutex::default(),
            sent: Mutex::default(),
        }
    }

    /// A provider whose sessions all do `cues`.
    #[must_use]
    pub fn always(cues: Vec<Cue>) -> Self {
        Self {
            repeats: Some(cues),
            ..Self::new([])
        }
    }

    /// The same provider, which takes audio at `sample_rate` only.
    #[must_use]
    pub fn at(mut self, sample_rate: u32) -> Self {
        self.sample_rate = Some(sample_rate);
        self
    }

    /// The same provider, which finds no pauses: only the client ends
    /// phrases.
    #[must_use]
    pub fn without_pauses(mut self) -> Self {
        self.pauseless = true;
        self
    }

    /// The same provider, which allows a session of `lasts` at most. It does
    /// not end one itself.
    #[must_use]
    pub fn lasting(mut self, lasts: Duration) -> Self {
        self.lasts = Some(lasts);
        self
    }

    /// The same provider, which says when it was last heard from.
    #[must_use]
    pub fn watched(mut self) -> Self {
        self.watched = true;
        self
    }

    /// The requests so far, in order.
    #[must_use]
    pub fn requests(&self) -> Vec<LiveRequest> {
        locked(&self.requests).clone()
    }

    /// What each session that opened was sent, in order.
    #[must_use]
    pub fn sent(&self) -> Vec<Sent> {
        let sent = locked(&self.sent);
        sent.iter().map(|sent| sent.borrow().clone()).collect()
    }

    /// Waits until the last session that opened was sent what `enough` says.
    pub async fn wait_for(&self, enough: impl FnMut(&Sent) -> bool) {
        let mut sent = locked(&self.sent)
            .last()
            .expect("a session has opened")
            .clone();
        // The sender is gone once the session is over; what was sent stays.
        let _ = sent.wait_for(enough).await;
    }
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[async_trait]
impl SttProvider for ScriptedLive {
    async fn transcribe(&self, _request: SttRequest) -> Result<Transcript, ProviderError> {
        Err(ProviderError::new(
            ErrorKind::UnsupportedCapability,
            "scripted: live only",
        ))
    }

    fn hears_live(&self) -> bool {
        true
    }

    async fn live(&self, request: LiveRequest) -> Result<LiveSession, ProviderError> {
        let sample_rate = self.sample_rate.unwrap_or(request.sample_rate);
        let finds_pauses = request.turns != Turns::Committed && !self.pauseless;
        let number = {
            let mut requests = locked(&self.requests);
            requests.push(request);
            requests.len()
        };
        let mut cues: VecDeque<Cue> = locked(&self.sessions)
            .pop_front()
            .or_else(|| self.repeats.clone())
            .expect("the script has no cues for this session")
            .into();
        while let Some(Cue::Wait(time)) = cues.front() {
            let time = *time;
            cues.pop_front();
            tokio::time::sleep(time).await;
        }
        if let Some(Cue::Fail(error)) = cues.front() {
            return Err(error.clone());
        }
        let (sender, sent) = watch::channel(Sent::default());
        let sender = Arc::new(sender);
        locked(&self.sent).push(sent.clone());
        Ok(LiveSession {
            sample_rate,
            finds_pauses,
            lasts: self.lasts,
            input: Box::new(Input(Arc::clone(&sender))),
            events: Box::new(Events {
                cues,
                until: None,
                sent,
                sender,
                id: format!("session-{number}"),
                heard_from: self.watched.then(Instant::now),
            }),
        })
    }
}

struct Input(Arc<watch::Sender<Sent>>);

impl Input {
    /// Notes what was sent; an error when the session is over.
    fn note(&self, change: impl FnOnce(&mut Sent)) -> Result<(), ProviderError> {
        if self.0.borrow().closed {
            return Err(ProviderError::new(ErrorKind::Transport, "scripted: closed"));
        }
        self.0.send_modify(change);
        Ok(())
    }
}

#[async_trait]
impl LiveInput for Input {
    async fn audio(&mut self, audio: Bytes) -> Result<(), ProviderError> {
        self.note(|sent| sent.audio.extend_from_slice(&audio))
    }

    async fn commit(&mut self) -> Result<(), ProviderError> {
        self.note(|sent| sent.commits += 1)
    }

    async fn keep_open(&mut self) -> Result<(), ProviderError> {
        self.note(|sent| sent.kept_open += 1)
    }

    async fn finish(&mut self) -> Result<(), ProviderError> {
        self.note(|sent| sent.finished = true)
    }
}

struct Events {
    cues: VecDeque<Cue>,
    /// The end of the wait under way.
    until: Option<Instant>,
    sent: watch::Receiver<Sent>,
    sender: Arc<watch::Sender<Sent>>,
    id: String,
    heard_from: Option<Instant>,
}

impl Events {
    async fn sent(&mut self, enough: impl FnMut(&Sent) -> bool) {
        // This half holds a sender, so the wait never fails.
        let _ = self.sent.wait_for(enough).await;
    }
}

#[async_trait]
impl LiveEvents for Events {
    async fn next(&mut self) -> Result<Option<LiveEvent>, ProviderError> {
        // A cue is taken out only once it is done, so that this future may
        // be dropped at any wait.
        loop {
            match self.cues.front().cloned() {
                None => {
                    self.sent(|sent| sent.finished).await;
                    return Ok(None);
                }
                Some(Cue::Say(event)) => {
                    self.cues.pop_front();
                    self.heard_from = self.heard_from.map(|_| Instant::now());
                    return Ok(Some(event));
                }
                Some(Cue::Fail(error)) => {
                    self.cues.pop_front();
                    return Err(error);
                }
                Some(Cue::Wait(time)) => {
                    let until = *self.until.get_or_insert_with(|| Instant::now() + time);
                    tokio::time::sleep_until(until).await;
                    self.until = None;
                }
                Some(Cue::Heard(bytes)) => self.sent(|sent| sent.audio.len() >= bytes).await,
                Some(Cue::Commits(count)) => self.sent(|sent| sent.commits >= count).await,
            }
            self.cues.pop_front();
        }
    }

    fn provider_requests(&self) -> Vec<String> {
        vec![self.id.clone()]
    }

    fn heard_from(&self) -> Option<Instant> {
        self.heard_from
    }
}

impl Drop for Events {
    fn drop(&mut self) {
        self.sender.send_modify(|sent| sent.closed = true);
    }
}
