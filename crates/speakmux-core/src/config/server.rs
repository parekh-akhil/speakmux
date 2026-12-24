//! The gateway's own settings: `[server]`, `[server.auth]`, `[chunking]`
//! and `[streaming]`.
//!
//! They hold for the whole gateway; a chain has no table of them. The
//! defaults are in the `Default` implementation of each type and nowhere
//! else.

use std::fmt;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use super::SecretRef;
use crate::speech::AudioFormat;

/// The port of the default `listen` address.
const DEFAULT_PORT: u16 = 8080;

/// The default `max_request_bytes`: 25 MiB.
const DEFAULT_MAX_REQUEST_BYTES: u64 = 25 * 1024 * 1024;

/// The default `direct_deadline_ms`.
const DEFAULT_DIRECT_DEADLINE_MS: u64 = 30_000;

/// The default `header_read_timeout_ms`.
const DEFAULT_HEADER_READ_TIMEOUT_MS: u64 = 10_000;

/// The default `body_read_timeout_ms`.
const DEFAULT_BODY_READ_TIMEOUT_MS: u64 = 60_000;

/// The default `write_timeout_ms`: more than the 35 seconds or so that a
/// client playing speech while it downloads it can take for one step.
const DEFAULT_WRITE_TIMEOUT_MS: u64 = 60_000;

/// The default `shutdown_grace_ms`.
const DEFAULT_SHUTDOWN_GRACE_MS: u64 = 10_000;

/// The default `max_connections`.
const DEFAULT_MAX_CONNECTIONS: u32 = 1024;

/// The host name `listen` may write in place of an address.
const LOCALHOST: &str = "localhost";

/// `[server]`: how the server listens and answers.
#[derive(Debug, Clone, PartialEq)]
pub struct ServerConfig {
    /// The address and port to listen on. Default `127.0.0.1:8080`.
    pub listen: Listen,
    /// The largest request body accepted, in bytes, from 1024 (1 KiB) to
    /// 1073741824 (1 GiB). Default 26214400 (25 MiB).
    pub max_request_bytes: u64,
    /// The audio format of speech when a request names none: one of the
    /// names of [`AudioFormat::ALL`]. Default `wav`.
    pub default_speech_format: AudioFormat,
    /// The deadline of a request that names `provider/model` directly, in
    /// milliseconds, from 1 to 86400000 (24 hours). Default 30000.
    pub direct_deadline_ms: u64,
    /// How long a client has to send the headers of a request, in
    /// milliseconds, from 1 to 86400000 (24 hours): a connection whose
    /// request headers have not all arrived by then is closed without an
    /// answer. The same limit holds for a connection kept open between two
    /// requests (the idle time of keep-alive) and for a connection that
    /// sends nothing at all. Default 10000.
    pub header_read_timeout_ms: u64,
    /// How long reading the body of one request may take, in milliseconds,
    /// from 1 to 86400000 (24 hours), counted from when the server starts
    /// reading it: a request whose body has not all arrived by then gets
    /// 408 `request_timeout`. Default 60000.
    pub body_read_timeout_ms: u64,
    /// How long a write to a client may go without progress, in
    /// milliseconds, from 1 to 86400000 (24 hours): when the operating
    /// system takes nothing more for that long, because the client does not
    /// read its answers, the connection is closed. The time starts again
    /// whenever some of an answer is taken, so it does not limit how long a
    /// whole answer may take. Default 60000.
    ///
    /// An operating system takes an answer in steps: once its buffers are
    /// full it takes more only after the client has read a good part of
    /// them, measured at about 458 KB on Windows and 0.6 to 1.6 MB on Linux.
    /// A client that plays WAV at 24 kHz, 48 KB a second, while it downloads
    /// it can therefore take about 35 seconds from one step to the next.
    pub write_timeout_ms: u64,
    /// How long requests in progress may still take once the server is told
    /// to stop, in milliseconds, from 1 to 86400000 (24 hours): after that
    /// the connections left are closed and the server stops. Default 10000.
    pub shutdown_grace_ms: u64,
    /// The most connections served at once, from 1 to 65535. While that
    /// many are open the server accepts no other; a client that connects
    /// then waits in the operating system's listen backlog until one
    /// closes. Default 1024.
    pub max_connections: u32,
    /// Whether a provider's own error text is written to the log. It never
    /// goes into an answer. Default `false`.
    pub log_provider_messages: bool,
    /// `[server.auth]`: the gateway's own keys.
    pub auth: AuthConfig,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            listen: Listen::from(SocketAddr::from((Ipv4Addr::LOCALHOST, DEFAULT_PORT))),
            max_request_bytes: DEFAULT_MAX_REQUEST_BYTES,
            default_speech_format: AudioFormat::Wav,
            direct_deadline_ms: DEFAULT_DIRECT_DEADLINE_MS,
            header_read_timeout_ms: DEFAULT_HEADER_READ_TIMEOUT_MS,
            body_read_timeout_ms: DEFAULT_BODY_READ_TIMEOUT_MS,
            write_timeout_ms: DEFAULT_WRITE_TIMEOUT_MS,
            shutdown_grace_ms: DEFAULT_SHUTDOWN_GRACE_MS,
            max_connections: DEFAULT_MAX_CONNECTIONS,
            log_provider_messages: false,
            auth: AuthConfig::default(),
        }
    }
}

impl ServerConfig {
    /// [`direct_deadline_ms`](Self::direct_deadline_ms) as a [`Duration`].
    #[must_use]
    pub fn direct_deadline(&self) -> Duration {
        Duration::from_millis(self.direct_deadline_ms)
    }

    /// [`header_read_timeout_ms`](Self::header_read_timeout_ms) as a
    /// [`Duration`].
    #[must_use]
    pub fn header_read_timeout(&self) -> Duration {
        Duration::from_millis(self.header_read_timeout_ms)
    }

    /// [`body_read_timeout_ms`](Self::body_read_timeout_ms) as a
    /// [`Duration`].
    #[must_use]
    pub fn body_read_timeout(&self) -> Duration {
        Duration::from_millis(self.body_read_timeout_ms)
    }

    /// [`write_timeout_ms`](Self::write_timeout_ms) as a [`Duration`].
    #[must_use]
    pub fn write_timeout(&self) -> Duration {
        Duration::from_millis(self.write_timeout_ms)
    }

    /// [`shutdown_grace_ms`](Self::shutdown_grace_ms) as a [`Duration`].
    #[must_use]
    pub fn shutdown_grace(&self) -> Duration {
        Duration::from_millis(self.shutdown_grace_ms)
    }

    /// Every field of `[server]` in the order of the declaration, without
    /// `auth`, which is a table of its own: its name as the file writes it,
    /// and its value as the file would write it.
    #[must_use]
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        let Self {
            listen,
            max_request_bytes,
            default_speech_format,
            direct_deadline_ms,
            header_read_timeout_ms,
            body_read_timeout_ms,
            write_timeout_ms,
            shutdown_grace_ms,
            max_connections,
            log_provider_messages,
            auth: _,
        } = self;
        vec![
            ("listen", format!("{:?}", listen.to_string())),
            ("max_request_bytes", max_request_bytes.to_string()),
            (
                "default_speech_format",
                format!("{:?}", default_speech_format.extension()),
            ),
            ("direct_deadline_ms", direct_deadline_ms.to_string()),
            ("header_read_timeout_ms", header_read_timeout_ms.to_string()),
            ("body_read_timeout_ms", body_read_timeout_ms.to_string()),
            ("write_timeout_ms", write_timeout_ms.to_string()),
            ("shutdown_grace_ms", shutdown_grace_ms.to_string()),
            ("max_connections", max_connections.to_string()),
            ("log_provider_messages", log_provider_messages.to_string()),
        ]
    }
}

/// `[server.auth]`: the keys a client sends as `Authorization: Bearer <key>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthConfig {
    /// Whether a request needs a key. Default `true`. With `true`, a server
    /// needs at least one key in `keys` (see
    /// [`Config::serving_problems`](super::Config::serving_problems)), though
    /// a file without one loads; `false` is allowed only while `listen` is a
    /// loopback address (see [`Listen::is_loopback`]).
    pub enabled: bool,
    /// The keys, each a reference to an environment variable, none twice.
    /// Default none. While authentication is on, each variable must be set
    /// when the server starts.
    pub keys: Vec<SecretRef>,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            keys: Vec::new(),
        }
    }
}

impl AuthConfig {
    /// Every field of `[server.auth]` in the order of the declaration: its
    /// name as the file writes it, and its value as the file would write
    /// it. A key is shown by its reference, `env:NAME`.
    #[must_use]
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        let Self { enabled, keys } = self;
        let keys: Vec<String> = keys.iter().map(|key| format!("\"{key}\"")).collect();
        vec![
            ("enabled", enabled.to_string()),
            ("keys", format!("[{}]", keys.join(", "))),
        ]
    }
}

section! {
    /// `[chunking]`: splitting text longer than a target accepts into pieces
    /// spoken one after another by the same target.
    ChunkingConfig,
    /// The fields of `[chunking]` that the file sets.
    ChunkingOverride {
        /// Whether text over a target's `max_chars` is split. With `false`
        /// such text is refused for that target. Default `true`.
        enabled: bool = true,
        /// The most pieces one target may be sent for one text, a count of
        /// pieces from 1 to 1000. Text that would need more pieces for a
        /// target, at that target's `max_chars`, is refused for that target
        /// with `input_too_large` before any call. Default 32.
        max_pieces: u32 = 32,
    }
}

section! {
    /// `[streaming]`: speech that is sent on to the client while it is made,
    /// and live transcription.
    StreamingConfig,
    /// The fields of `[streaming]` that the file sets.
    StreamingOverride {
        /// Whether a speech request may ask for it with `stream_format`.
        /// With `false`, `"audio"` gets a whole answer and `"sse"` is
        /// refused, and so are live transcriptions. Default `true`.
        enabled: bool = true,
        /// The longest wait for the next piece of audio from a provider
        /// after the first, in milliseconds; the first has the deadline of
        /// its step. Speech that waits longer is broken off. Default 15000.
        idle_timeout_ms: u64 = 15_000,
        /// The most live transcriptions at once, a count from 1 to 1000.
        /// Default 20.
        max_sessions: u32 = 20,
        /// How long a live transcription may last, in seconds. Default 3600.
        max_session_seconds: u32 = 3_600,
        /// How long a live transcription may go without audio from its
        /// client, in seconds. Default 60.
        client_idle_seconds: u32 = 60,
    }
}

impl StreamingConfig {
    /// `idle_timeout_ms` as a [`Duration`].
    #[must_use]
    pub fn idle_timeout(&self) -> Duration {
        Duration::from_millis(self.idle_timeout_ms)
    }

    /// `max_session_seconds` as a [`Duration`].
    #[must_use]
    pub fn max_session(&self) -> Duration {
        Duration::from_secs(u64::from(self.max_session_seconds))
    }

    /// `client_idle_seconds` as a [`Duration`].
    #[must_use]
    pub fn client_idle(&self) -> Duration {
        Duration::from_secs(u64::from(self.client_idle_seconds))
    }
}

/// The address the server listens on: an IP address and a port, or
/// `localhost` and a port.
///
/// `localhost` stands for `127.0.0.1`, so that the address does not depend
/// on how the machine resolves the name. Port 0 lets the system choose one.
/// It prints as it was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listen {
    written: String,
    addr: SocketAddr,
}

impl Listen {
    /// Reads `host:port`, where host is an IPv4 address, an IPv6 address in
    /// brackets (`[::1]:8080`) or `localhost` in lowercase, and the port is
    /// written in decimal digits.
    ///
    /// `None` for anything else, such as an address without a port or
    /// another host name. There is no error value that could carry the
    /// text, because text written in the wrong place may be a secret.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let addr = match text
            .strip_prefix(LOCALHOST)
            .and_then(|rest| rest.strip_prefix(':'))
        {
            Some(port) => SocketAddr::from((Ipv4Addr::LOCALHOST, decimal_port(port)?)),
            None => text.parse().ok()?,
        };
        Some(Self {
            written: text.to_owned(),
            addr,
        })
    }

    /// The socket address to bind.
    #[must_use]
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Whether only this machine can reach the address: any address of
    /// `127.0.0.0/8`, `::1`, or `localhost`. An IPv6 address that maps an
    /// IPv4 one, such as `[::ffff:127.0.0.1]`, is judged as that IPv4
    /// address. `0.0.0.0` and `::` listen on every interface and are not
    /// loopback addresses.
    #[must_use]
    pub fn is_loopback(&self) -> bool {
        self.addr.ip().to_canonical().is_loopback()
    }
}

impl From<SocketAddr> for Listen {
    fn from(addr: SocketAddr) -> Self {
        Self {
            written: addr.to_string(),
            addr,
        }
    }
}

impl fmt::Display for Listen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.written)
    }
}

/// A port written in decimal digits only, with no sign.
fn decimal_port(text: &str) -> Option<u16> {
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten()
}
