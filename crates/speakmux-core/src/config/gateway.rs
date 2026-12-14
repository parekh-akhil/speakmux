//! Checks of the gateway's own tables: `[server]`, `[server.auth]` and
//! `[chunking]`.

use toml::Spanned;

use super::error::Findings;
use super::names::quoted;
use super::providers::reference;
use super::raw::{RawAuth, RawChunking, RawServer};
use super::values::{millis, no_duplicates, request_bytes};
use super::{
    AuthConfig, ChunkingConfig, ChunkingOverride, ConfigErrorKind, Listen, SecretRef, ServerConfig,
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
    let direct_deadline_ms = millis(raw.direct_deadline_ms.as_ref(), "direct_deadline_ms", out);
    let server = ServerConfig {
        listen: listen.unwrap_or(default.listen),
        max_request_bytes: max_request_bytes.unwrap_or(default.max_request_bytes),
        default_speech_format: speech_format.unwrap_or(default.default_speech_format),
        direct_deadline_ms: direct_deadline_ms.unwrap_or(default.direct_deadline_ms),
        log_provider_messages: raw
            .log_provider_messages
            .unwrap_or(default.log_provider_messages),
        auth: auth(raw.auth.as_ref(), out),
    };
    open_to_a_network(raw, &server, out);
    server
}

/// What `[chunking]` sets.
pub(super) fn chunking(raw: &RawChunking) -> ChunkingConfig {
    ChunkingConfig::default().with(&ChunkingOverride {
        enabled: raw.enabled,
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

/// `[server.auth]`: the switch and the keys, each a reference, none twice,
/// and at least one while authentication is on.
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
    if enabled && written.is_none_or(|keys| keys.get_ref().is_empty()) {
        // The place that says most about it: the empty list, the switch, the
        // table, or the start of a file that writes none of them.
        let at = written
            .map(|keys| keys.span().start)
            .or(switch.map(|switch| switch.span().start))
            .or(raw.map(|table| table.span().start))
            .unwrap_or(0);
        out.push(
            at,
            ConfigErrorKind::NoKeys,
            "authentication is on (`enabled` in `[server.auth]`, `true` by default) and no \
             gateway key is listed: write `keys = [\"env:NAME\"]` in `[server.auth]`, or \
             `enabled = false` there while `listen` is a loopback address"
                .to_owned(),
        );
    }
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
             authentication may be off only while `listen` is `127.0.0.1`, `::1` or \
             `localhost` with a port"
                .to_owned(),
        );
    }
}
