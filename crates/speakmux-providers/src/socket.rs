//! A WebSocket to a provider, opened with the HTTP client of the adapter, so
//! that it has the same TLS settings, proxy and headers as every other
//! request.

use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use reqwest::header::{
    CONNECTION, HeaderValue, SEC_WEBSOCKET_ACCEPT, SEC_WEBSOCKET_KEY, SEC_WEBSOCKET_VERSION,
    UPGRADE,
};
use reqwest::{RequestBuilder, Response, StatusCode, Upgraded};
use speakmux_core::speech::{ErrorKind, ProviderError};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::client::generate_key;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};

use crate::upstream;

/// The longest message a provider may send.
const MAX_MESSAGE: usize = 1_024 * 1_024;

/// The half that sends.
pub(crate) type Sender = SplitSink<WebSocketStream<Upgraded>, Message>;

/// The half that receives.
pub(crate) type Receiver = SplitStream<WebSocketStream<Upgraded>>;

/// The key of a request for a WebSocket, which its answer must prove to have
/// read.
pub(crate) struct Key(String);

/// `request`, a `GET`, as the request for a WebSocket.
pub(crate) fn asking(request: RequestBuilder) -> (RequestBuilder, Key) {
    let key = generate_key();
    let request = request
        .header(CONNECTION, HeaderValue::from_static("Upgrade"))
        .header(UPGRADE, HeaderValue::from_static("websocket"))
        .header(SEC_WEBSOCKET_VERSION, HeaderValue::from_static("13"))
        .header(SEC_WEBSOCKET_KEY, &key);
    (request, Key(key))
}

/// The WebSocket `answer` opens, in its two halves. An answer that is no
/// success is for the adapter to read before.
///
/// # Errors
///
/// Returns an `InvalidResponse` error when the answer opens none, and a
/// `Transport` error when the connection is lost.
pub(crate) async fn opened(
    answer: Response,
    key: &Key,
) -> Result<(Sender, Receiver), ProviderError> {
    let proven = answer
        .headers()
        .get(SEC_WEBSOCKET_ACCEPT)
        .is_some_and(|accept| accept.as_bytes() == derive_accept_key(key.0.as_bytes()).as_bytes());
    if answer.status() != StatusCode::SWITCHING_PROTOCOLS || !proven {
        return Err(ProviderError::new(
            ErrorKind::InvalidResponse,
            "the provider did not open a live session",
        )
        .with_status(answer.status().as_u16()));
    }
    let connection = answer
        .upgrade()
        .await
        .map_err(|failure| upstream::from_send(&failure))?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE))
        .max_frame_size(Some(MAX_MESSAGE));
    let socket = WebSocketStream::from_raw_socket(connection, Role::Client, Some(config)).await;
    Ok(socket.split())
}

/// Sends `message`.
///
/// # Errors
///
/// Returns a `Transport` error when the connection is lost.
pub(crate) async fn send(sender: &mut Sender, message: Message) -> Result<(), ProviderError> {
    sender.send(message).await.map_err(|_| lost())
}

/// The error of a session whose connection was lost.
pub(crate) fn lost() -> ProviderError {
    ProviderError::new(
        ErrorKind::Transport,
        "the connection of the live session was lost",
    )
}
