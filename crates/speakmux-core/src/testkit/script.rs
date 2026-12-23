//! A text-to-speech provider that plays a script: audio in timed pieces,
//! silences and breaks, without a server.

use std::collections::VecDeque;
use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;

use crate::speech::{
    AudioSource, ErrorKind, ProviderError, Speech, SpeechStream, Tokens, TtsProvider, TtsRequest,
    Voice,
};

/// One thing a [`ScriptedSpeech`] does during a call.
#[derive(Debug, Clone)]
pub enum Beat {
    /// It sends this audio.
    Audio(Bytes),
    /// It sends nothing for this long.
    Wait(Duration),
    /// It fails. As the first beat of a call, but for waits, the call itself
    /// fails; later its audio breaks.
    Fail(ProviderError),
}

impl Beat {
    /// Audio of these bytes.
    #[must_use]
    pub fn audio(bytes: &[u8]) -> Self {
        Self::Audio(Bytes::copy_from_slice(bytes))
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

/// A provider that streams what its script says, one list of beats for each
/// call. A call after the last list panics, except that a script made with
/// [`always`](Self::always) repeats.
pub struct ScriptedSpeech {
    calls: Mutex<VecDeque<Vec<Beat>>>,
    repeats: Option<Vec<Beat>>,
    tokens: Option<Tokens>,
    heard: Mutex<Vec<TtsRequest>>,
    open: Arc<AtomicUsize>,
}

impl fmt::Debug for ScriptedSpeech {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScriptedSpeech")
            .field("open", &self.open())
            .finish_non_exhaustive()
    }
}

impl ScriptedSpeech {
    /// A provider that answers its first call with the first of `calls`, and
    /// so on.
    #[must_use]
    pub fn new(calls: impl IntoIterator<Item = Vec<Beat>>) -> Self {
        Self {
            calls: Mutex::new(calls.into_iter().collect()),
            repeats: None,
            tokens: None,
            heard: Mutex::new(Vec::new()),
            open: Arc::default(),
        }
    }

    /// A provider that answers every call with `beats`.
    #[must_use]
    pub fn always(beats: Vec<Beat>) -> Self {
        Self {
            repeats: Some(beats),
            ..Self::new([])
        }
    }

    /// The same provider, which counts `tokens` for each call.
    #[must_use]
    pub fn counting(mut self, tokens: Tokens) -> Self {
        self.tokens = Some(tokens);
        self
    }

    /// The requests of the calls so far, in order.
    #[must_use]
    pub fn heard(&self) -> Vec<TtsRequest> {
        self.heard
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// How many calls are under way: called, and their audio neither at its
    /// end nor dropped.
    #[must_use]
    pub fn open(&self) -> usize {
        self.open.load(Ordering::SeqCst)
    }

    fn next_call(&self) -> VecDeque<Beat> {
        let mut calls = self.calls.lock().unwrap_or_else(PoisonError::into_inner);
        calls
            .pop_front()
            .or_else(|| self.repeats.clone())
            .expect("the script has no answer for this call")
            .into()
    }
}

#[async_trait]
impl TtsProvider for ScriptedSpeech {
    /// The audio of a whole call, once it is complete.
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError> {
        let mut stream = self.stream(request).await?;
        let mut audio = Vec::new();
        while let Some(piece) = stream.audio.next().await? {
            audio.extend_from_slice(&piece);
        }
        Ok(Speech {
            audio: audio.into(),
            format: stream.format,
            ignored: stream.ignored,
            tokens: self.tokens,
            provider_requests: stream.provider_requests,
        })
    }

    async fn stream(&self, request: TtsRequest) -> Result<SpeechStream, ProviderError> {
        let format = request.format;
        let number = {
            let mut heard = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
            heard.push(request);
            heard.len()
        };
        let mut audio = Script {
            beats: self.next_call(),
            tokens: self.tokens,
            _open: Open::new(&self.open),
        };
        while let Some(Beat::Wait(time)) = audio.beats.front() {
            let time = *time;
            audio.beats.pop_front();
            tokio::time::sleep(time).await;
        }
        if let Some(Beat::Fail(error)) = audio.beats.front() {
            return Err(error.clone());
        }
        Ok(SpeechStream {
            format,
            ignored: Vec::new(),
            provider_requests: vec![format!("call-{number}")],
            as_made: true,
            audio: Box::new(audio),
        })
    }

    async fn voices(&self, _model: &str) -> Result<Vec<Voice>, ProviderError> {
        Ok(Vec::new())
    }
}

/// The audio of one call.
struct Script {
    beats: VecDeque<Beat>,
    tokens: Option<Tokens>,
    _open: Open,
}

#[async_trait]
impl AudioSource for Script {
    async fn next(&mut self) -> Result<Option<Bytes>, ProviderError> {
        loop {
            match self.beats.pop_front() {
                None => return Ok(None),
                Some(Beat::Audio(bytes)) => return Ok(Some(bytes)),
                Some(Beat::Fail(error)) => return Err(error),
                Some(Beat::Wait(time)) => tokio::time::sleep(time).await,
            }
        }
    }

    fn tokens(&self) -> Option<Tokens> {
        self.tokens
    }
}

/// Counts a call as under way while it lives.
struct Open(Arc<AtomicUsize>);

impl Open {
    fn new(count: &Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(Arc::clone(count))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}
