//! The log of the server: one line per request, written through `tracing`
//! at level `INFO` with the target `speakmux::request`.
//!
//! A line holds the method, the path, the status of the answer and the time
//! the answer took in milliseconds; the subscriber the binary installs adds
//! the time of day. It never holds the query of the URL, a header, the body
//! of the request or of the answer: a key, audio or text to speak never
//! reaches the log this way.

use std::time::Instant;

use axum::extract::Request;
use axum::middleware::Next;
use axum::response::Response;

/// The target of the request lines, by which a subscriber can choose them.
pub const TARGET: &str = "speakmux::request";

/// Runs `request` and writes its line once the answer is ready.
pub(crate) async fn log_request(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    let began = Instant::now();
    let response = next.run(request).await;
    let latency_ms = u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX);
    tracing::info!(
        target: TARGET,
        method = %method,
        path = %path,
        status = response.status().as_u16(),
        latency_ms,
        "request"
    );
    response
}
