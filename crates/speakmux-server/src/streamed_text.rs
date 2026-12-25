//! A transcript sent on to the client while it is found, as the server-sent
//! events of the OpenAI API, each a line `data: ` with a JSON object:
//!
//! - `{"type": "transcript.text.delta", "delta": "<text>"}` for each piece,
//! - `{"type": "transcript.text.done", "text": "<all of it>"}` once at the
//!   end, with the tokens as `usage` when the provider counted them,
//! - `{"type": "error", "error": {...}}` in place of that when the
//!   transcript breaks off, with the error object of every other error
//!   answer.
//!
//! The body and its end are those of [streamed speech](crate::streamed).

use axum::response::Response;
use bytes::Bytes;
use serde_json::json;
use speakmux_core::routing::words::StreamedTranscript;
use speakmux_core::speech::{Tokens, Transcript};
use tokio::sync::{mpsc, oneshot};

use crate::ending::Complete;
use crate::streamed::{BrokeOff, EVENTS, End, Over, begin, broken, event, made};

const BROKE_OFF: &str =
    "the provider failed before the end of the transcript, which is not complete";

type Sender = mpsc::Sender<Result<Bytes, BrokeOff>>;

/// The answer that sends `transcript` on, from now on. `seconds` is the
/// length of the clip, when it is known without the provider.
pub(crate) fn answer(transcript: StreamedTranscript, seconds: Option<f64>) -> Response {
    let (sender, over, response) = begin(EVENTS);
    tokio::spawn(send(transcript, seconds, sender, over));
    response
}

/// Sends `transcript` to `sender` until it ends or the client leaves, then
/// says how it went.
async fn send(
    mut transcript: StreamedTranscript,
    seconds: Option<f64>,
    sender: Sender,
    over: oneshot::Sender<Complete>,
) {
    let end = tokio::select! {
        biased;
        () = sender.closed() => End::ClientLeft,
        end = events(&mut transcript, &sender) => end,
    };
    let whole = transcript.transcript();
    let how = Over {
        how: made(transcript.as_made()),
        end,
        later: transcript.broke().cloned().into_iter().collect(),
        seconds: whole
            .and_then(|whole| whole.duration_seconds)
            .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
            .or(seconds),
        tokens: whole.and_then(|whole| whole.tokens),
        provider_requests: whole
            .map(|whole| whole.provider_requests.clone())
            .unwrap_or_default(),
    };
    let language = whole.and_then(|whole| whole.language.clone());
    // Nobody waits only when the server stops.
    let _ = over.send(Box::new(move |line| {
        if let Some(facts) = &mut line.facts
            && facts.language.is_none()
        {
            facts.language = language;
        }
        how.complete(line);
    }));
}

/// Sends the pieces of `transcript` and its end.
async fn events(transcript: &mut StreamedTranscript, sender: &Sender) -> End {
    loop {
        let (event, end) = match transcript.next().await {
            Ok(Some(text)) => (
                event(&json!({ "type": "transcript.text.delta", "delta": text })),
                None,
            ),
            Ok(None) => (done(transcript.transcript()), Some(End::Complete)),
            Err(error) => (broken(&error, BROKE_OFF), Some(End::Broken)),
        };
        if sender.send(Ok(event)).await.is_err() {
            return End::ClientLeft;
        }
        if let Some(end) = end {
            return end;
        }
    }
}

fn done(transcript: Option<&Transcript>) -> Bytes {
    let text = transcript.map_or("", |transcript| &transcript.text);
    let mut object = json!({ "type": "transcript.text.done", "text": text });
    if let Some(tokens) = transcript.and_then(|transcript| transcript.tokens) {
        object["usage"] = usage(tokens);
    }
    event(&object)
}

/// `tokens` in the shape of OpenAI's events.
fn usage(tokens: Tokens) -> serde_json::Value {
    let input = tokens.audio_in.saturating_add(tokens.text_in);
    let output = tokens.audio_out.saturating_add(tokens.text_out);
    json!({
        "type": "tokens",
        "input_tokens": input,
        "input_token_details": {
            "audio_tokens": tokens.audio_in,
            "text_tokens": tokens.text_in,
        },
        "output_tokens": output,
        "total_tokens": input.saturating_add(output),
    })
}
