//! Live transcription through the WebSocket at `<base URL>/stt/v3/stream`.
//!
//! The headers and the messages are those of
//! <https://docs.gnani.ai/api/STT/stt-websocket>, read on 2026-12-24. The
//! audio goes as binary messages of exactly 1,024 bytes, at the speed of
//! speech. Gnani finds the utterances itself and gives each one whole, once
//! it is over: there are no words before that, and no times.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use reqwest::header::HeaderValue;
use serde::Deserialize;
use speakmux_core::speech::{
    ErrorKind, LiveEvent, LiveInput, LiveRequest, LiveSession, ProviderError, Turns as Ending,
};
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

use super::stt::{FIND_THE_LANGUAGE, FORMAT, settings};
use super::{Gnani, error};
use crate::session::{Events, Reading, Told};
use crate::socket;
use crate::turns::Turns;

/// The bytes of one message of audio, 512 samples.
const PIECE: usize = 1_024;

/// The rate the audio is brought to, in Hz, unless the client has the other
/// one Gnani hears as it is.
const RATE: u32 = 16_000;
const TELEPHONE: u32 = 8_000;

/// How long Gnani keeps a session open in which nobody speaks: the longest
/// it can be asked for, in seconds. The gateway has a limit of its own.
const IDLE: &str = "900";

/// The longest Gnani lets a session go on.
const LASTS: Duration = Duration::from_secs(900);

/// The silences Gnani takes for the end of an utterance, in milliseconds.
const SILENCES: std::ops::RangeInclusive<u32> = 100..=2_000;

/// How much of the time it plays a piece of audio takes to send. Audio that
/// was held while the session opened catches up this way, and a client that
/// sends a file at once is slowed down: Gnani hears the utterances of a
/// burst less well.
const PACE: f64 = 0.8;

/// How much audio may go ahead of that pace.
const AHEAD: Duration = Duration::from_millis(200);

/// How long Gnani may take to say why it closes a session it just opened.
const REASON: Duration = Duration::from_secs(1);

/// How long the words of an utterance may take after its end. In the live run
/// of 2026-12-24 `prisma-v2.5` gave none within four seconds.
const WORDS: Duration = Duration::from_secs(10);

const COMMIT: &str = r#"{"type":"commit"}"#;

impl Gnani {
    /// Opens a live session: a `GET <base URL>/stt/v3/stream` that becomes a
    /// WebSocket. The headers hold the settings of a transcription of a clip
    /// (`language_code`, `format=transcribe`, `model`, `keyterms`), the rate
    /// of the audio as `x-sample-rate`, and as `x-min-silence-ms` the
    /// silence that ends an utterance, from 100 to 2,000. The session is
    /// open once Gnani says `connected`.
    ///
    /// When only the client ends phrases, Gnani still ends utterances: they
    /// are the settled words of a phrase, which `commit` ends.
    ///
    /// # Errors
    ///
    /// Those of a transcription of a clip, before anything is sent and by
    /// the status of the answer; and the error Gnani says before
    /// `connected`, of kind `InvalidRequest` when it closes the session for
    /// a setting, else `Upstream`.
    pub(super) async fn open_session(
        &self,
        request: LiveRequest,
    ) -> Result<LiveSession, ProviderError> {
        let settings = settings(
            &request.model,
            request.language.as_deref(),
            request.prompt.as_deref(),
        )?;
        let rate = if request.sample_rate == TELEPHONE {
            TELEPHONE
        } else {
            RATE
        };
        let language = settings.language.clone();
        let mut get = self
            .context
            .http
            .get(self.stream.clone())
            .header(
                "language_code",
                language.as_deref().unwrap_or(FIND_THE_LANGUAGE),
            )
            .header("format", FORMAT)
            .header("model", &request.model)
            .header("x-sample-rate", rate)
            .header("x-idle-timeout-sec", IDLE);
        if let Ending::Detected {
            silence_ms: Some(silence),
            ..
        } = request.turns
        {
            let silence = silence.clamp(*SILENCES.start(), *SILENCES.end());
            get = get.header("x-min-silence-ms", silence);
        }
        if !settings.terms.is_empty() {
            get = get.header("keyterms", in_ascii(&settings.terms)?);
        }
        let (get, key) = socket::asking(get);
        let answer = self.open(get).await?;
        let (sender, mut receiver) = socket::opened(answer, &key).await?;
        let id = self.connected(&mut receiver).await?;
        let (tell, told) = mpsc::unbounded_channel();
        let sent = Arc::new(AtomicU64::new(0));
        let utterances = Utterances {
            turns: Turns::new(language, request.turns == Ending::Committed).expecting(WORDS),
            sent: Arc::clone(&sent),
            rate,
        };
        Ok(LiveSession {
            sample_rate: rate,
            finds_pauses: request.turns != Ending::Committed,
            lasts: Some(LASTS),
            input: Box::new(Input {
                sender,
                tell,
                rate,
                sent,
                rest: BytesMut::new(),
                unended: false,
                next: None,
            }),
            events: Box::new(Events::new(receiver, told, utterances).with_id(id)),
        })
    }

    /// Waits until Gnani says the session is open; its id, when it has one.
    async fn connected(
        &self,
        receiver: &mut socket::Receiver,
    ) -> Result<Option<String>, ProviderError> {
        let mut refused: Option<ProviderError> = None;
        loop {
            let next = match &refused {
                None => receiver.next().await,
                Some(_) => timeout(REASON, receiver.next()).await.unwrap_or(None),
            };
            match next {
                Some(Ok(Message::Text(text))) => match read(text.as_bytes())? {
                    Heard::Connected { request_id } => return Ok(request_id),
                    Heard::Error => {
                        let credential = self.context.credential.expose();
                        refused = Some(error::from_event(text.as_bytes(), credential));
                    }
                    _ => {}
                },
                Some(Ok(Message::Close(frame))) => {
                    let policy = frame.is_some_and(|frame| frame.code == CloseCode::Policy);
                    return Err(match refused {
                        Some(error) if policy => {
                            ProviderError::new(ErrorKind::InvalidRequest, error.to_string())
                        }
                        Some(error) => error,
                        None if policy => ProviderError::new(ErrorKind::InvalidRequest, CLOSED),
                        None => ProviderError::new(ErrorKind::Upstream, CLOSED),
                    });
                }
                Some(Ok(_)) => {}
                None | Some(Err(_)) => return Err(refused.unwrap_or_else(socket::lost)),
            }
        }
    }
}

const CLOSED: &str = "the provider closed the live session before it was open";

/// `terms` as a JSON list in ASCII, as a header can hold it.
fn in_ascii(terms: &[&str]) -> Result<HeaderValue, ProviderError> {
    let json = serde_json::json!(terms).to_string();
    let mut ascii = String::with_capacity(json.len());
    for character in json.chars() {
        if character.is_ascii() {
            ascii.push(character);
        } else {
            for unit in character.encode_utf16(&mut [0; 2]) {
                ascii.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    HeaderValue::from_str(&ascii).map_err(|_| {
        ProviderError::new(
            ErrorKind::InvalidRequest,
            "the key terms cannot be sent to the provider",
        )
    })
}

/// What Gnani says, with only the fields the adapter reads.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Heard {
    Connected {
        #[serde(default)]
        request_id: Option<String>,
    },
    SpeechStart,
    Transcript {
        text: String,
        #[serde(default)]
        detected_language_code: Option<String>,
    },
    Error,
    /// `processing`, `settings_updated` and what may be added.
    #[serde(other)]
    Other,
}

fn read(message: &[u8]) -> Result<Heard, ProviderError> {
    serde_json::from_slice(message).map_err(|_| {
        ProviderError::new(
            ErrorKind::InvalidResponse,
            "a message of the live session cannot be read",
        )
    })
}

struct Input {
    sender: socket::Sender,
    tell: mpsc::UnboundedSender<Told>,
    rate: u32,
    /// The bytes of audio sent so far.
    sent: Arc<AtomicU64>,
    /// Audio that does not fill a message yet.
    rest: BytesMut,
    /// Whether audio came since the last end of a phrase.
    unended: bool,
    /// When the next piece may go.
    next: Option<Instant>,
}

impl Input {
    /// Sends one message of audio when it is time for it.
    async fn piece(&mut self, piece: Bytes) -> Result<(), ProviderError> {
        let now = Instant::now();
        let next = self.next.map_or(now, |next| next.max(now));
        if next > now + AHEAD {
            sleep_until(next - AHEAD).await;
        }
        self.next = Some(next + Duration::from_secs_f64(seconds(PIECE as u64, self.rate) * PACE));
        socket::send(&mut self.sender, Message::Binary(piece)).await?;
        self.sent.fetch_add(PIECE as u64, Ordering::Relaxed);
        Ok(())
    }

    /// Sends the audio that is left, with silence after it to fill the
    /// message, and ends the utterance.
    async fn flush(&mut self) -> Result<(), ProviderError> {
        if !self.rest.is_empty() {
            self.rest.resize(PIECE, 0);
            let last = self.rest.split().freeze();
            self.piece(last).await?;
        }
        socket::send(&mut self.sender, Message::text(COMMIT)).await
    }
}

/// How long `bytes` of audio at `rate` play.
#[allow(clippy::cast_precision_loss)]
fn seconds(bytes: u64, rate: u32) -> f64 {
    // Exact for sessions far longer than any may be.
    bytes as f64 / 2.0 / f64::from(rate.max(1))
}

#[async_trait]
impl LiveInput for Input {
    async fn audio(&mut self, audio: Bytes) -> Result<(), ProviderError> {
        self.unended = true;
        self.rest.extend_from_slice(&audio);
        while self.rest.len() >= PIECE {
            let piece = self.rest.split_to(PIECE).freeze();
            self.piece(piece).await?;
        }
        Ok(())
    }

    async fn commit(&mut self) -> Result<(), ProviderError> {
        self.unended = false;
        // The other half knows of it before an answer can come. It is gone
        // only when the session is over.
        let at = seconds(self.sent.load(Ordering::Relaxed), self.rate);
        let _ = self.tell.send(Told::Ended(at));
        self.flush().await
    }

    async fn finish(&mut self) -> Result<(), ProviderError> {
        let unended = self.unended;
        let _ = self.tell.send(Told::Finishing { unended });
        if unended { self.flush().await } else { Ok(()) }
    }
}

/// Gnani's messages, read as phrases.
struct Utterances {
    turns: Turns,
    /// The bytes of audio sent so far.
    sent: Arc<AtomicU64>,
    rate: u32,
}

impl Reading for Utterances {
    fn read(&mut self, message: &[u8]) -> Result<(), ProviderError> {
        self.turns.touch();
        match read(message)? {
            // Gnani gives no place in the audio, so it is where the audio is
            // now, a little after the first word.
            Heard::SpeechStart => {
                self.turns.begun();
                let at = seconds(self.sent.load(Ordering::Relaxed), self.rate);
                self.turns.say(LiveEvent::SpeechStarted { at });
            }
            Heard::Transcript {
                text,
                detected_language_code,
            } => {
                let language = detected_language_code.filter(|code| !code.trim().is_empty());
                self.turns.settled(&text, language);
                self.turns.uttered();
            }
            // Also that of one utterance, after which Gnani goes on: its
            // words are lost, and a transcript that lacks them must not look
            // complete.
            Heard::Error => {
                return Err(ProviderError::new(
                    ErrorKind::Upstream,
                    "the provider reported an error in the live session",
                ));
            }
            Heard::Connected { .. } | Heard::Other => {}
        }
        Ok(())
    }

    fn end_at(&mut self, _at: f64) {
        self.turns.end();
    }

    fn finishing(&mut self, unended: bool) {
        self.turns.finishing(unended);
    }

    fn next(&mut self) -> Option<LiveEvent> {
        self.turns.next()
    }

    fn is_over(&self) -> bool {
        self.turns.is_over()
    }

    fn quiet_at(&self) -> Option<Instant> {
        self.turns.quiet_at()
    }

    fn quiet(&mut self) {
        self.turns.quiet();
    }

    fn finish(&mut self) {
        self.turns.finish();
    }
}
