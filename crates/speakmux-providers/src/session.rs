//! The half of a live session that gives the words, for every provider
//! whose session is a WebSocket: it waits for messages and hands them to the
//! [`Reading`] of the adapter, which knows what they mean.

use async_trait::async_trait;
use futures_util::StreamExt;
use speakmux_core::speech::{ErrorKind, LiveEvent, LiveEvents, ProviderError};
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until};
use tokio_tungstenite::tungstenite::Message;

use crate::socket;

/// What the half that sends tells the half that receives.
#[derive(Debug)]
pub(crate) enum Told {
    /// A phrase was ended after this many seconds of audio.
    Ended(f64),
    /// No more audio comes. `unended`: some came since the last phrase was
    /// ended.
    Finishing { unended: bool },
}

/// How the messages of a provider become events.
pub(crate) trait Reading: Send {
    /// Reads one message.
    ///
    /// # Errors
    ///
    /// Returns the error that breaks the session: of a message that cannot
    /// be read, or that reports one.
    fn read(&mut self, message: &[u8]) -> Result<(), ProviderError>;

    /// The client ended a phrase after `at` seconds of audio.
    fn end_at(&mut self, at: f64);

    /// The provider was asked for its last words.
    fn finishing(&mut self, _unended: bool) {}

    /// What is to be said next.
    fn next(&mut self) -> Option<LiveEvent>;

    /// Whether the last words are said, for a provider that does not close
    /// the session itself.
    fn is_over(&self) -> bool {
        false
    }

    /// When to stop waiting for a message, if none comes until then.
    fn quiet_at(&self) -> Option<Instant>;

    /// No message came until [`quiet_at`](Self::quiet_at).
    fn quiet(&mut self);

    /// The session was closed after the provider was asked to: what is left
    /// is said.
    fn finish(&mut self);
}

/// The events of a session, read by `R`.
pub(crate) struct Events<R> {
    receiver: socket::Receiver,
    told: mpsc::UnboundedReceiver<Told>,
    reading: R,
    /// Whether the provider was asked to end the session.
    finishing: bool,
    over: bool,
    /// The ids the provider gave the session.
    ids: Vec<String>,
    /// When the last message came, for a provider that answers all speech
    /// at once.
    heard_from: Option<Instant>,
}

impl<R: Reading> Events<R> {
    pub(crate) fn new(
        receiver: socket::Receiver,
        told: mpsc::UnboundedReceiver<Told>,
        reading: R,
    ) -> Self {
        Self {
            receiver,
            told,
            reading,
            finishing: false,
            over: false,
            ids: Vec::new(),
            heard_from: None,
        }
    }

    /// With the `id` the provider gave the session.
    pub(crate) fn with_id(mut self, id: Option<String>) -> Self {
        self.ids.extend(id);
        self
    }

    /// Says when the provider was last heard from
    /// ([`LiveEvents::heard_from`]).
    pub(crate) fn watched(mut self) -> Self {
        self.heard_from = Some(Instant::now());
        self
    }

    fn hear(&mut self, told: &Told) {
        match told {
            Told::Ended(at) => self.reading.end_at(*at),
            Told::Finishing { unended } => {
                self.finishing = true;
                self.reading.finishing(*unended);
            }
        }
    }

    fn read(&mut self, message: &[u8]) -> Result<(), ProviderError> {
        if let Some(heard_from) = &mut self.heard_from {
            *heard_from = Instant::now();
        }
        self.reading.read(message).inspect_err(|_| self.over = true)
    }

    /// The connection is over: with the last words when it was asked for.
    fn end(&mut self) -> Result<(), ProviderError> {
        while let Ok(told) = self.told.try_recv() {
            self.hear(&told);
        }
        self.over = true;
        if self.finishing {
            self.reading.finish();
            Ok(())
        } else {
            Err(ProviderError::new(
                ErrorKind::Upstream,
                "the provider ended the live session",
            ))
        }
    }
}

#[async_trait]
impl<R: Reading> LiveEvents for Events<R> {
    async fn next(&mut self) -> Result<Option<LiveEvent>, ProviderError> {
        // Between two waits everything is kept in `self`, so that this
        // future may be dropped at any of them.
        loop {
            if let Some(event) = self.reading.next() {
                return Ok(Some(event));
            }
            if self.over || self.reading.is_over() {
                return Ok(None);
            }
            let quiet = self.reading.quiet_at();
            tokio::select! {
                biased;
                Some(told) = self.told.recv() => self.hear(&told),
                message = self.receiver.next() => match message {
                    Some(Ok(Message::Text(text))) => self.read(text.as_bytes())?,
                    Some(Ok(Message::Binary(bytes))) => self.read(&bytes)?,
                    Some(Ok(Message::Close(_))) | None => self.end()?,
                    Some(Ok(_)) => {}
                    Some(Err(_)) if self.finishing => self.end()?,
                    Some(Err(_)) => {
                        self.over = true;
                        return Err(socket::lost());
                    }
                },
                () = async {
                    match quiet {
                        Some(at) => sleep_until(at).await,
                        None => std::future::pending().await,
                    }
                } => self.reading.quiet(),
            }
        }
    }

    fn provider_requests(&self) -> Vec<String> {
        self.ids.clone()
    }

    fn heard_from(&self) -> Option<Instant> {
        self.heard_from
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
pub(crate) mod tests {
    use std::time::Duration;

    use super::*;

    /// Every text until the end: `!` before a phrase the client ended, `.`
    /// before another, and the kind of the error that broke the session.
    pub(crate) async fn said(events: &mut Box<dyn LiveEvents>) -> (Vec<String>, Option<ErrorKind>) {
        let mut said = Vec::new();
        loop {
            let next = tokio::time::timeout(Duration::from_secs(5), events.next()).await;
            match next.expect("the session says nothing") {
                Ok(Some(LiveEvent::Phrase(phrase))) if phrase.committed => {
                    said.push(format!("!{}", phrase.text));
                }
                Ok(Some(LiveEvent::Phrase(phrase))) => said.push(format!(".{}", phrase.text)),
                Ok(Some(LiveEvent::Partial { text } | LiveEvent::Settled { text })) => {
                    said.push(text)
                }
                Ok(Some(LiveEvent::SpeechStarted { .. })) => {}
                Ok(None) => return (said, None),
                Err(error) => return (said, Some(error.kind())),
            }
        }
    }
}
