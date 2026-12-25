//! Speech sent on to the client while it is made.
//!
//! The answer has one of two bodies ([`StreamForm`]): the audio itself, or
//! server-sent events in the shape of the OpenAI API, each a line `data: `
//! with a JSON object:
//!
//! - `{"type": "speech.audio.delta", "audio": "<base64>"}` for each piece,
//! - `{"type": "speech.audio.done", "usage": {...}}` once at the end, with
//!   the tokens the provider counted, or `null` when it counts none,
//! - `{"type": "error", "error": {...}}` in place of that when the speech
//!   breaks off, with the error object of every other error answer.
//!
//! Audio that breaks off has no place for an error. The connection is then
//! closed without the end of the body, so the client's library reports an
//! answer that is not complete, and not a short one.
//!
//! A task of its own reads the speech and fills a buffer the connection
//! empties. When the client reads slowly the buffer fills, at most
//! [`HELD`] pieces of [`PIECE`] bytes, and the task reads no more from the
//! provider. When the client leaves, the task drops the speech, which ends
//! the call to the provider. At its end it says how the speech went
//! ([`Over`]) for the log ([`Ending`]).

use std::fmt;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use axum::body::{Body, HttpBody};
use axum::http::{HeaderValue, header};
use axum::response::Response;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use hyper::body::Frame;
use serde_json::{Value, json};
use speakmux_core::routing::stream::StreamedSpeech;
use speakmux_core::routing::trace::Attempt;
use speakmux_core::speech::{ProviderError, Tokens};
use speakmux_store::usage::{CLIENT_CLOSED, STREAM_BROKEN};
use tokio::sync::{mpsc, oneshot};

use crate::ending::{Complete, Ending};
use crate::error::{ApiError, Code};
use crate::log::Line;

/// The most audio sent as one piece, in bytes.
const PIECE: usize = 32 * 1_024;

/// The most pieces held for a client that reads slowly: with [`PIECE`] and
/// base64, 1 MiB.
const HELD: usize = 24;

/// The media type of server-sent events.
pub(crate) const EVENTS: &str = "text/event-stream; charset=utf-8";

const BROKE_OFF: &str = "the provider failed before the end of the speech, which is not complete";

/// How a client wants speech sent on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StreamForm {
    /// The audio itself.
    Audio,
    /// Server-sent events.
    Events,
}

/// `X-Speakmux-Streamed` for `speech`.
pub(crate) fn how(speech: &StreamedSpeech) -> &'static str {
    made(speech.as_made())
}

/// The same for an answer the provider sends `as_made`, or not.
pub(crate) fn made(as_made: bool) -> &'static str {
    if as_made { "provider" } else { "pieces" }
}

/// The answer that sends `speech` on in `form`, from now on.
pub(crate) fn answer(speech: StreamedSpeech, form: StreamForm) -> Response {
    let content_type = match form {
        StreamForm::Audio => speech.format().mime(),
        StreamForm::Events => EVENTS,
    };
    let (sender, over, response) = begin(content_type);
    tokio::spawn(send(speech, form, sender, over));
    response
}

/// An answer of `content_type` whose body is what goes to the sender, and
/// where to say that it is over.
pub(crate) fn begin(
    content_type: &'static str,
) -> (
    mpsc::Sender<Result<Bytes, BrokeOff>>,
    oneshot::Sender<Complete>,
    Response,
) {
    let (sender, over, mut response) = open();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    (sender, over, response)
}

/// The same, with no header yet.
pub(crate) fn open() -> (
    mpsc::Sender<Result<Bytes, BrokeOff>>,
    oneshot::Sender<Complete>,
    Response,
) {
    let (sender, receiver) = mpsc::channel(HELD);
    let (over, ending) = Ending::new();
    let mut response = Response::new(Body::new(Sent {
        receiver,
        held_back: false,
    }));
    response.extensions_mut().insert(ending);
    (sender, over, response)
}

/// How a streamed answer went, once it is over.
pub(crate) struct Over {
    pub(crate) how: &'static str,
    pub(crate) end: End,
    pub(crate) later: Vec<Attempt>,
    pub(crate) seconds: Option<f64>,
    pub(crate) tokens: Option<Tokens>,
    pub(crate) provider_requests: Vec<String>,
}

pub(crate) enum End {
    Complete,
    Broken,
    ClientLeft,
}

impl Over {
    /// Adds what is known now to `line`, that of the answer.
    pub(crate) fn complete(self, line: &mut Line) {
        line.streamed = Some(self.how);
        line.cut_short = match self.end {
            End::Complete => None,
            End::Broken => Some(STREAM_BROKEN),
            End::ClientLeft => Some(CLIENT_CLOSED),
        };
        if let Some(routing) = &mut line.routing {
            routing.attempts.extend(self.later);
        }
        if let Some(facts) = &mut line.facts {
            facts.audio_seconds = self.seconds;
            facts.tokens = self.tokens;
            facts.provider_requests = self.provider_requests;
        }
    }
}

/// Sends `speech` to `sender` until it ends or the client leaves, then says
/// how it went.
async fn send(
    mut speech: StreamedSpeech,
    form: StreamForm,
    sender: mpsc::Sender<Result<Bytes, BrokeOff>>,
    over: oneshot::Sender<Complete>,
) {
    let end = tokio::select! {
        biased;
        () = sender.closed() => End::ClientLeft,
        end = pieces(&mut speech, form, &sender) => end,
    };
    let how = Over {
        how: how(&speech),
        end,
        later: speech.later_attempts().to_vec(),
        seconds: speech.seconds(),
        tokens: speech.tokens(),
        provider_requests: speech.provider_requests().to_vec(),
    };
    // Nobody waits only when the server stops.
    let _ = over.send(Box::new(|line| how.complete(line)));
}

/// Sends the pieces of `speech` and its end in `form`.
async fn pieces(
    speech: &mut StreamedSpeech,
    form: StreamForm,
    sender: &mpsc::Sender<Result<Bytes, BrokeOff>>,
) -> End {
    let (last, end) = loop {
        match (speech.next().await, form) {
            (Ok(Some(audio)), _) => {
                if !piece(audio, form, sender).await {
                    return End::ClientLeft;
                }
            }
            (Ok(None), StreamForm::Audio) => return End::Complete,
            (Ok(None), StreamForm::Events) => break (Ok(done(speech.tokens())), End::Complete),
            (Err(_), StreamForm::Audio) => break (Err(BrokeOff), End::Broken),
            (Err(error), StreamForm::Events) => break (Ok(broken(&error, BROKE_OFF)), End::Broken),
        }
    };
    match sender.send(last).await {
        Ok(()) => end,
        Err(_) => End::ClientLeft,
    }
}

/// Sends `audio` in `form`, cut at [`PIECE`]; `false` when the client left.
async fn piece(
    mut audio: Bytes,
    form: StreamForm,
    sender: &mpsc::Sender<Result<Bytes, BrokeOff>>,
) -> bool {
    while !audio.is_empty() {
        let cut = audio.split_to(audio.len().min(PIECE));
        let sent = match form {
            StreamForm::Audio => cut,
            StreamForm::Events => delta(&cut),
        };
        if sender.send(Ok(sent)).await.is_err() {
            return false;
        }
    }
    true
}

/// `object` as one event.
pub(crate) fn event(object: &Value) -> Bytes {
    Bytes::from(format!("data: {object}\n\n"))
}

fn delta(audio: &[u8]) -> Bytes {
    event(&json!({ "type": "speech.audio.delta", "audio": STANDARD.encode(audio) }))
}

fn done(tokens: Option<Tokens>) -> Bytes {
    let usage = tokens.map(|tokens| {
        let input = tokens.text_in.saturating_add(tokens.audio_in);
        let output = tokens.text_out.saturating_add(tokens.audio_out);
        json!({
            "input_tokens": input,
            "output_tokens": output,
            "total_tokens": input.saturating_add(output),
        })
    });
    event(&json!({ "type": "speech.audio.done", "usage": usage }))
}

/// The event of an answer that `error` broke, with `message`. It repeats
/// nothing of the provider's.
pub(crate) fn broken(error: &ProviderError, message: &'static str) -> Bytes {
    let error = ApiError::new(Code::of_kind(error.kind()), message);
    event(&json!({ "type": "error", "error": error.object() }))
}

/// Ends a body without its end, which closes the connection.
#[derive(Debug)]
pub(crate) struct BrokeOff;

impl fmt::Display for BrokeOff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the answer broke off")
    }
}

impl std::error::Error for BrokeOff {}

/// The body: what the task has sent. Dropping it tells the task that the
/// client has left.
struct Sent {
    receiver: mpsc::Receiver<Result<Bytes, BrokeOff>>,
    /// Whether the end of a broken speech was held back once.
    held_back: bool,
}

impl HttpBody for Sent {
    type Data = Bytes;
    type Error = BrokeOff;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, BrokeOff>>> {
        if self.held_back {
            return Poll::Ready(Some(Err(BrokeOff)));
        }
        match ready!(self.receiver.poll_recv(context)) {
            None => Poll::Ready(None),
            Some(Ok(piece)) => Poll::Ready(Some(Ok(Frame::data(piece)))),
            Some(Err(BrokeOff)) => {
                // The connection throws away what it has not written yet
                // when a body fails, and writes when a body has to wait. So
                // the audio before the break gets its turn first.
                self.held_back = true;
                context.waker().wake_by_ref();
                Poll::Pending
            }
        }
    }
}
