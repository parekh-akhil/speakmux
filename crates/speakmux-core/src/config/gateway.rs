//! Checks of the gateway's own tables: `[server]`, `[server.auth]`,
//! `[chunking]` and `[streaming]`.

use toml::Spanned;

use super::error::Findings;
use super::names::quoted;
use super::providers::reference;
use super::raw::{RawAuth, RawChunking, RawServer, RawStreaming, Whole};
use super::values::{connections, count, millis, no_duplicates, request_bytes, seconds};
use super::{
    AuthConfig, ChunkingConfig, ChunkingOverride, ConfigErrorKind, Listen, SecretRef, ServerConfig,
    StreamingConfig, StreamingOverride,
};
use crate::speech::AudioFormat;

/// Checks `[server]` and `[server.auth]`. A value that is refused leaves its
/// default in place, and a finding says why.
pub(super) fn server(raw: &RawServer, out: &mut Findings) -> ServerConfig {
    let default = ServerConfig::default();
    let listen = raw.listen.as_ref().and_then(|raw| listen(raw, out));
    let max_request_bytes = request_bytes(raw.max_request_bytes.as_ref(), "max_request_bytes", out);
    let speech_format = raw
        .default_speech_format
        .as_ref()
        .and_then(|raw| speech_format(raw, out));
    let time =
        |raw: &Option<Spanned<Whole>>, name, out: &mut Findings| millis(raw.as_ref(), name, out);
    let direct_deadline_ms = time(&raw.direct_deadline_ms, "direct_deadline_ms", out);
    let header_read_timeout_ms = time(&raw.header_read_timeout_ms, "header_read_timeout_ms", out);
    let body_read_timeout_ms = time(&raw.body_read_timeout_ms, "body_read_timeout_ms", out);
    let write_timeout_ms = time(&raw.write_timeout_ms, "write_timeout_ms", out);
    let shutdown_grace_ms = time(&raw.shutdown_grace_ms, "shutdown_grace_ms", out);
    let max_connections = connections(raw.max_connections.as_ref(), "max_connections", out);
    let server = ServerConfig {
        listen: listen.unwrap_or(default.listen),
        max_request_bytes: max_request_bytes.unwrap_or(default.max_request_bytes),
        default_speech_format: speech_format.unwrap_or(default.default_speech_format),
        direct_deadline_ms: direct_deadline_ms.unwrap_or(default.direct_deadline_ms),
        header_read_timeout_ms: header_read_timeout_ms.unwrap_or(default.header_read_timeout_ms),
        body_read_timeout_ms: body_read_timeout_ms.unwrap_or(default.body_read_timeout_ms),
        write_timeout_ms: write_timeout_ms.unwrap_or(default.write_timeout_ms),
        shutdown_grace_ms: shutdown_grace_ms.unwrap_or(default.shutdown_grace_ms),
        max_connections: max_connections.unwrap_or(default.max_connections),
        log_provider_messages: raw
            .log_provider_messages
            .unwrap_or(default.log_provider_messages),
        auth: auth(raw.auth.as_ref(), out),
    };
    open_to_a_network(raw, &server, out);
    server
}

/// What `[chunking]` sets. A `max_pieces` that is refused leaves its
/// default in place, and a finding says why.
pub(super) fn chunking(raw: &RawChunking, out: &mut Findings) -> ChunkingConfig {
    ChunkingConfig::default().with(&ChunkingOverride {
        enabled: raw.enabled,
        max_pieces: count(raw.max_pieces.as_ref(), "max_pieces", out),
    })
}

/// What `[streaming]` sets. A number that is refused leaves its default in
/// place, and a finding says why.
pub(super) fn streaming(raw: &RawStreaming, out: &mut Findings) -> StreamingConfig {
    StreamingConfig::default().with(&StreamingOverride {
        enabled: raw.enabled,
        idle_timeout_ms: millis(raw.idle_timeout_ms.as_ref(), "idle_timeout_ms", out),
        max_sessions: count(raw.max_sessions.as_ref(), "max_sessions", out),
        max_session_seconds: seconds(raw.max_session_seconds.as_ref(), "max_session_seconds", out),
        client_idle_seconds: seconds(raw.client_idle_seconds.as_ref(), "client_idle_seconds", out),
    })
}

/// A `listen` address. The finding does not repeat what is written.
fn listen(raw: &Spanned<String>, out: &mut Findings) -> Option<Listen> {
    let found = Listen::parse(raw.get_ref());
    if found.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::InvalidAddress,
            "`listen` must be an IP address and a port, such as `127.0.0.1:8080` or \
             `[::1]:8080`, or `localhost` and a port; what is written here is not shown"
                .to_owned(),
        );
    }
    found
}

/// A `default_speech_format`. The finding does not repeat what is written.
fn speech_format(raw: &Spanned<String>, out: &mut Findings) -> Option<AudioFormat> {
    let found = AudioFormat::from_name(raw.get_ref());
    if found.is_none() {
        out.push(
            raw.span().start,
            ConfigErrorKind::UnknownFormat,
            format!(
                "`default_speech_format` must be one of {}",
                quoted(AudioFormat::ALL.map(|format| format.extension()))
            ),
        );
    }
    found
}

/// `[server.auth]`: the switch and the keys, each a reference, none twice.
/// Whether a key is listed while authentication is on is a question of
/// serving the file, not of reading it: see `Config::serving_problems`.
fn auth(raw: Option<&Spanned<RawAuth>>, out: &mut Findings) -> AuthConfig {
    let table = raw.map(Spanned::get_ref);
    let switch = table.and_then(|table| table.enabled.as_ref());
    let enabled = switch.map_or(AuthConfig::default().enabled, |switch| *switch.get_ref());
    let written = table.and_then(|table| table.keys.as_ref());
    let found: Vec<(usize, SecretRef)> = written
        .map(|keys| keys.get_ref().as_slice())
        .unwrap_or_default()
        .iter()
        .filter_map(|raw| Some((raw.span().start, reference(raw, "`keys`", out)?)))
        .collect();
    no_duplicates(&found, "`keys`", "each gateway key is listed once", out);
    AuthConfig {
        enabled,
        keys: found.into_iter().map(|(_, key)| key).collect(),
    }
}

/// Records a finding when authentication is off and `listen` is not a
/// loopback address. The default `listen` is one, so the finding is always
/// at the `listen` the file writes.
fn open_to_a_network(raw: &RawServer, server: &ServerConfig, out: &mut Findings) {
    if server.auth.enabled || server.listen.is_loopback() {
        return;
    }
    if let Some(written) = &raw.listen {
        out.push(
            written.span().start,
            ConfigErrorKind::AuthRequired,
            "`listen` is not a loopback address and authentication is off (`enabled = false` \
             in `[server.auth]`); a gateway reachable from a network needs a key, so \
             authentication may be off only while `listen` is a loopback address (127.0.0.0/8, \
             ::1 or localhost) with a port"
                .to_owned(),
        );
    }
}
