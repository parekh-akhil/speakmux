//! Live transcription through the WebSocket at `<base URL>/listen`.
//!
//! The parameters and the messages are those of
//! <https://developers.deepgram.com/reference/speech-to-text/listen-streaming>.
//! The audio goes as binary messages; `Finalize`, `KeepAlive` and
//! `CloseStream` are JSON.

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::StreamExt;
use speakmux_core::speech::{
    ErrorKind, LiveEvent, LiveEvents, LiveInput, LiveRequest, LiveSession, ProviderError, Turns,
};
use tokio::sync::mpsc;
use tokio::time::sleep_until;
use tokio_tungstenite::tungstenite::Message;
use url::Url;

use super::phrases::Phrases;
use super::{Deepgram, request_id};
use crate::{key_terms, socket};

/// What Deepgram is asked for when no language is named: its model for
/// speech that changes between ten languages. A live session cannot find the
/// language as a clip's transcription does.
const MANY_LANGUAGES: &str = "multi";

/// The shortest gap between words that Deepgram takes for the end of an
/// utterance, in milliseconds.
const MIN_UTTERANCE_GAP: u32 = 1_000;

const FINALIZE: &str = r#"{"type":"Finalize"}"#;
const KEEP_ALIVE: &str = r#"{"type":"KeepAlive"}"#;
const CLOSE_STREAM: &str = r#"{"type":"CloseStream"}"#;

impl Deepgram {
    /// Opens a live session: a `GET <base URL>/listen` that becomes a
    /// WebSocket. The query holds the `model`, the `language` or `multi`
    /// when the request names none, the form of the audio (`linear16`, one
    /// channel, at the rate of the client, which Deepgram takes as it is),
    /// one `keyterm` for each key term of the prompt, and what the session is
    /// to say: `smart_format`, `interim_results` and `vad_events`. A pause
    /// ends a phrase after `endpointing` milliseconds, with
    /// `utterance_end_ms` for speech over noise; `endpointing=false` when
    /// only the client ends one.
    ///
    /// # Errors
    ///
    /// Those of a transcription of a clip: Deepgram answers a key or a
    /// setting it refuses with a status before it opens the session.
    pub(super) async fn open_session(
        &self,
        request: LiveRequest,
    ) -> Result<LiveSession, ProviderError> {
        let language = request
            .language
            .clone()
            .filter(|language| !language.trim().is_empty());
        let url = session_url(&self.listen, &request, language.as_deref());
        let (get, key) = socket::asking(self.context.http.get(url));
        let answer = self.open(get).await?;
        let id = request_id(&answer);
        let (sender, receiver) = socket::opened(answer, &key).await?;
        let (tell, told) = mpsc::unbounded_channel();
        Ok(LiveSession {
            sample_rate: request.sample_rate,
            input: Box::new(Input {
                sender,
                tell,
                rate: request.sample_rate,
                bytes: 0,
            }),
            events: Box::new(Events {
                receiver,
                told,
                phrases: Phrases::new(language),
                finishing: false,
                over: false,
                id,
            }),
        })
    }
}

/// The address of a live session of `request` in `language`.
fn session_url(listen: &Url, request: &LiveRequest, language: Option<&str>) -> Url {
    let mut url = listen.clone();
    {
        let mut query = url.query_pairs_mut();
        query
            .append_pair("model", &request.model)
            .append_pair("language", language.unwrap_or(MANY_LANGUAGES))
            .append_pair("encoding", "linear16")
            .append_pair("sample_rate", &request.sample_rate.to_string())
            .append_pair("channels", "1")
            .append_pair("smart_format", "true")
            .append_pair("interim_results", "true")
            .append_pair("vad_events", "true");
        match request.turns {
            Turns::Committed => {
                query.append_pair("endpointing", "false");
            }
            Turns::Detected { silence_ms } => {
                if let Some(silence) = silence_ms {
                    query.append_pair("endpointing", &silence.to_string());
                }
                let gap = silence_ms.unwrap_or(0).max(MIN_UTTERANCE_GAP);
                query.append_pair("utterance_end_ms", &gap.to_string());
            }
        }
        let prompt = request.prompt.as_deref();
        for term in prompt.into_iter().flat_map(key_terms::of) {
            query.append_pair("keyterm", term);
        }
    }
    url
}

/// What the half that sends tells the half that receives.
enum Told {
    /// A phrase was ended after this many seconds of audio.
    Ended(f64),
    Finishing,
}

struct Input {
    sender: socket::Sender,
    tell: mpsc::UnboundedSender<Told>,
    /// The rate of the audio, in Hz.
    rate: u32,
    /// The audio sent so far.
    bytes: u64,
}

impl Input {
    async fn say(&mut self, message: &'static str) -> Result<(), ProviderError> {
        socket::send(&mut self.sender, Message::text(message)).await
    }

    /// The audio sent so far, in seconds.
    #[allow(clippy::cast_precision_loss)]
    fn seconds(&self) -> f64 {
        // Exact for sessions far longer than any may be.
        self.bytes as f64 / 2.0 / f64::from(self.rate.max(1))
    }
}

#[async_trait]
impl LiveInput for Input {
    async fn audio(&mut self, audio: Bytes) -> Result<(), ProviderError> {
        self.bytes += u64::try_from(audio.len()).unwrap_or(0);
        socket::send(&mut self.sender, Message::Binary(audio)).await
    }

    async fn commit(&mut self) -> Result<(), ProviderError> {
        // The other half knows of it before an answer can come. It is gone
        // only when the session is over.
        let _ = self.tell.send(Told::Ended(self.seconds()));
        self.say(FINALIZE).await
    }

    async fn keep_open(&mut self) -> Result<(), ProviderError> {
        self.say(KEEP_ALIVE).await
    }

    async fn finish(&mut self) -> Result<(), ProviderError> {
        let _ = self.tell.send(Told::Finishing);
        self.say(CLOSE_STREAM).await
    }
}

struct Events {
    receiver: socket::Receiver,
    told: mpsc::UnboundedReceiver<Told>,
    phrases: Phrases,
    /// Whether Deepgram was asked to end the session.
    finishing: bool,
    /// Whether it is over.
    over: bool,
    id: Option<String>,
}

impl Events {
    fn hear(&mut self, told: &Told) {
        match told {
            Told::Ended(at) => self.phrases.end_at(*at),
            Told::Finishing => self.finishing = true,
        }
    }

    /// The connection is over: with the last words when it was asked for.
    fn end(&mut self) -> Result<(), ProviderError> {
        while let Ok(told) = self.told.try_recv() {
            self.hear(&told);
        }
        self.over = true;
        if self.finishing {
            self.phrases.finish();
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
impl LiveEvents for Events {
    async fn next(&mut self) -> Result<Option<LiveEvent>, ProviderError> {
        // Between two waits everything is kept in `self`, so that this
        // future may be dropped at any of them.
        loop {
            if let Some(event) = self.phrases.next() {
                return Ok(Some(event));
            }
            if self.over {
                return Ok(None);
            }
            let quiet = self.phrases.quiet_at();
            tokio::select! {
                biased;
                Some(told) = self.told.recv() => self.hear(&told),
                message = self.receiver.next() => match message {
                    Some(Ok(Message::Text(text))) => {
                        if let Err(error) = self.phrases.read(text.as_str()) {
                            self.over = true;
                            return Err(error);
                        }
                    }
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
                } => self.phrases.quiet(),
            }
        }
    }

    fn provider_requests(&self) -> Vec<String> {
        self.id.iter().cloned().collect()
    }
}
