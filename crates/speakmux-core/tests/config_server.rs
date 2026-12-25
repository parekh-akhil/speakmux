//! The gateway-wide settings: `[server]`, `[chunking]` and their defaults and
//! ranges.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use config_common::single;
use speakmux_core::config::{
    AuthConfig, ChunkingConfig, Config, ConfigErrorKind, Listen, MAX_CONNECTIONS, MAX_MILLIS,
    MAX_REQUEST_BYTES, MIN_REQUEST_BYTES, ServerConfig, StreamingConfig, load,
};
use speakmux_core::speech::AudioFormat;

fn loaded(text: &str) -> Config {
    load(text, "config.toml").unwrap()
}

/// `[server]` holding `body`, which starts on line 2.
fn server(body: &str) -> String {
    format!("[server]\n{body}\n")
}

#[test]
fn the_defaults_are_those_of_the_record() {
    let server = ServerConfig::default();

    assert_eq!(server.listen.to_string(), "127.0.0.1:8080");
    assert_eq!(
        server.listen.addr(),
        SocketAddr::from((Ipv4Addr::LOCALHOST, 8080))
    );
    assert_eq!(server.max_request_bytes, 26_214_400);
    assert_eq!(server.default_speech_format, AudioFormat::Wav);
    assert_eq!(server.direct_deadline_ms, 30_000);
    assert_eq!(server.direct_deadline(), Duration::from_secs(30));
    assert_eq!(server.header_read_timeout_ms, 10_000);
    assert_eq!(server.header_read_timeout(), Duration::from_secs(10));
    assert_eq!(server.body_read_timeout_ms, 60_000);
    assert_eq!(server.body_read_timeout(), Duration::from_secs(60));
    assert_eq!(server.write_timeout_ms, 60_000);
    assert_eq!(server.write_timeout(), Duration::from_secs(60));
    assert_eq!(server.shutdown_grace_ms, 10_000);
    assert_eq!(server.shutdown_grace(), Duration::from_secs(10));
    assert_eq!(server.max_connections, 1024);
    assert!(!server.log_provider_messages);
    assert_eq!(
        server.auth,
        AuthConfig {
            enabled: true,
            keys: Vec::new()
        }
    );
    assert!(ChunkingConfig::default().enabled);
    assert_eq!(ChunkingConfig::default().max_pieces, 32);
}

#[test]
fn absent_sections_have_their_defaults() {
    let config = loaded("");

    assert_eq!(config.server, ServerConfig::default());
    assert_eq!(config.chunking, ChunkingConfig::default());
    assert_eq!(config.streaming, StreamingConfig::default());
}

#[test]
fn every_field_can_be_written() {
    let text = "[server]\nlisten = \"0.0.0.0:9000\"\nmax_request_bytes = 1024\n\
                default_speech_format = \"pcm\"\ndirect_deadline_ms = 5000\n\
                header_read_timeout_ms = 2000\nbody_read_timeout_ms = 3000\n\
                write_timeout_ms = 3500\nshutdown_grace_ms = 4000\nmax_connections = 9\nlog_provider_messages = true\n\n[server.auth]\nenabled = true\n\
                keys = [\"env:GATEWAY_A\", \"env:GATEWAY_B\"]\n\n[chunking]\nenabled = false\n\
                max_pieces = 7\n\n[streaming]\nenabled = false\nidle_timeout_ms = 2500\nmax_sessions = 3\n\
                max_session_seconds = 90\nclient_idle_seconds = 5\n";

    let config = loaded(text);

    let server = &config.server;
    assert_eq!(server.listen.to_string(), "0.0.0.0:9000");
    assert_eq!(server.max_request_bytes, 1024);
    assert_eq!(
        server.default_speech_format,
        AudioFormat::from_name("pcm").unwrap()
    );
    assert_eq!(server.direct_deadline_ms, 5000);
    assert_eq!(server.header_read_timeout_ms, 2000);
    assert_eq!(server.body_read_timeout_ms, 3000);
    assert_eq!(server.write_timeout_ms, 3500);
    assert_eq!(server.shutdown_grace_ms, 4000);
    assert_eq!(server.max_connections, 9);
    assert!(server.log_provider_messages);
    assert!(server.auth.enabled);
    let names: Vec<&str> = server.auth.keys.iter().map(|key| key.name()).collect();
    assert_eq!(names, ["GATEWAY_A", "GATEWAY_B"]);
    assert!(!config.chunking.enabled);
    assert_eq!(config.chunking.max_pieces, 7);
    assert!(!config.streaming.enabled);
    assert_eq!(config.streaming.idle_timeout_ms, 2500);
    assert_eq!(config.streaming.max_sessions, 3);
    assert_eq!(config.streaming.max_session().as_secs(), 90);
    assert_eq!(config.streaming.client_idle().as_secs(), 5);
}

#[test]
fn the_fields_are_listed_as_the_file_writes_them() {
    let fields = ServerConfig::default().fields();

    assert_eq!(
        fields,
        [
            ("listen", "\"127.0.0.1:8080\"".to_owned()),
            ("max_request_bytes", "26214400".to_owned()),
            ("default_speech_format", "\"wav\"".to_owned()),
            ("direct_deadline_ms", "30000".to_owned()),
            ("header_read_timeout_ms", "10000".to_owned()),
            ("body_read_timeout_ms", "60000".to_owned()),
            ("write_timeout_ms", "60000".to_owned()),
            ("shutdown_grace_ms", "10000".to_owned()),
            ("max_connections", "1024".to_owned()),
            ("log_provider_messages", "false".to_owned()),
        ]
    );
    assert_eq!(
        AuthConfig::default().fields(),
        [("enabled", "true".to_owned()), ("keys", "[]".to_owned())]
    );
    let keyed = loaded("[server.auth]\nkeys = [\"env:A\", \"env:B\"]\n");
    assert_eq!(
        keyed.server.auth.fields()[1],
        ("keys", "[\"env:A\", \"env:B\"]".to_owned())
    );
    assert_eq!(
        ChunkingConfig::default().fields(),
        [
            ("enabled", "true".to_owned()),
            ("max_pieces", "32".to_owned())
        ]
    );
}

#[test]
fn idle_timeout_ms_is_a_time_of_at_most_a_day() {
    for allowed in [1, 86_400_000] {
        let config = loaded(&format!("[streaming]\nidle_timeout_ms = {allowed}\n"));
        assert_eq!(config.streaming.idle_timeout_ms, allowed);
    }
    for refused in ["0", "86400001"] {
        let text = format!("[streaming]\nidle_timeout_ms = {refused}\n");
        let error = single(&text, ConfigErrorKind::OutOfRange, 2);
        assert!(error.message.contains("`idle_timeout_ms`"), "{error}");
    }
}

#[test]
fn the_limits_of_live_sessions_have_their_ranges() {
    for (field, most) in [
        ("max_sessions", 1_000),
        ("max_session_seconds", 86_400),
        ("client_idle_seconds", 86_400),
    ] {
        for allowed in [1, most] {
            loaded(&format!("[streaming]\n{field} = {allowed}\n"));
        }
        for refused in [0, most + 1] {
            let text = format!("[streaming]\n{field} = {refused}\n");
            let error = single(&text, ConfigErrorKind::OutOfRange, 2);
            assert!(error.message.contains(field), "{error}");
        }
    }
}

#[test]
fn max_pieces_is_from_one_to_one_thousand() {
    for allowed in [1, 1_000] {
        let config = loaded(&format!("[chunking]\nmax_pieces = {allowed}\n"));
        assert_eq!(config.chunking.max_pieces, allowed);
    }
    for refused in ["0", "-1", "1001"] {
        let text = format!("[chunking]\nmax_pieces = {refused}\n");
        let error = single(&text, ConfigErrorKind::OutOfRange, 2);
        assert!(error.message.contains("`max_pieces`"), "{error}");
        assert!(error.message.contains("1000"), "{error}");
    }
}

#[test]
fn max_request_bytes_is_from_one_kib_to_one_gib() {
    assert_eq!(MIN_REQUEST_BYTES, 1024);
    assert_eq!(MAX_REQUEST_BYTES, 1024 * 1024 * 1024);
    for allowed in [MIN_REQUEST_BYTES, MAX_REQUEST_BYTES] {
        let config = loaded(&server(&format!("max_request_bytes = {allowed}")));
        assert_eq!(config.server.max_request_bytes, allowed);
    }
    for refused in [
        "0".to_owned(),
        "-1".to_owned(),
        (MIN_REQUEST_BYTES - 1).to_string(),
        (MAX_REQUEST_BYTES + 1).to_string(),
    ] {
        let text = server(&format!("max_request_bytes = {refused}"));
        let error = single(&text, ConfigErrorKind::OutOfRange, 2);
        assert!(error.message.contains("`max_request_bytes`"), "{error}");
        assert!(error.message.contains("1024") && error.message.contains("1073741824"));
    }
}

/// A field of `[server]` that holds milliseconds.
type Millis = fn(&ServerConfig) -> u64;

#[test]
fn every_time_of_the_server_has_the_range_of_every_time() {
    let times: [(&str, Millis); 5] = [
        ("direct_deadline_ms", |server| server.direct_deadline_ms),
        ("header_read_timeout_ms", |server| {
            server.header_read_timeout_ms
        }),
        ("body_read_timeout_ms", |server| server.body_read_timeout_ms),
        ("write_timeout_ms", |server| server.write_timeout_ms),
        ("shutdown_grace_ms", |server| server.shutdown_grace_ms),
    ];
    for (name, value) in times {
        for allowed in [1, MAX_MILLIS] {
            let config = loaded(&server(&format!("{name} = {allowed}")));
            assert_eq!(value(&config.server), allowed, "{name}");
        }
        for refused in ["0".to_owned(), (MAX_MILLIS + 1).to_string()] {
            let text = server(&format!("{name} = {refused}"));
            let error = single(&text, ConfigErrorKind::OutOfRange, 2);
            assert!(error.message.contains(&format!("`{name}`")), "{error}");
        }
    }
}

#[test]
fn max_connections_is_a_count_from_1_to_65535() {
    for allowed in [1, MAX_CONNECTIONS] {
        let config = loaded(&server(&format!("max_connections = {allowed}")));
        assert_eq!(config.server.max_connections, allowed);
    }
    assert_eq!(MAX_CONNECTIONS, 65_535);
    for refused in ["0", "65536", "-1"] {
        let text = server(&format!("max_connections = {refused}"));
        let error = single(&text, ConfigErrorKind::OutOfRange, 2);
        assert!(error.message.contains("`max_connections`"), "{error}");
        assert!(error.message.contains("65535"), "{error}");
    }
}

#[test]
fn default_speech_format_is_the_name_of_a_format() {
    for format in AudioFormat::ALL {
        let name = format.extension();
        let config = loaded(&server(&format!("default_speech_format = \"{name}\"")));
        assert_eq!(config.server.default_speech_format, format, "{name}");
    }
    for refused in ["WAV", "aac", "", "audio/wav"] {
        let text = server(&format!("default_speech_format = \"{refused}\""));
        let error = single(&text, ConfigErrorKind::UnknownFormat, 2);
        assert!(
            error
                .message
                .contains("`wav`, `mp3`, `flac`, `ogg`, `opus`, `webm`, `m4a`, `pcm`"),
            "{error}"
        );
    }
}

#[test]
fn listen_is_an_address_and_a_port() {
    for (written, addr) in [
        ("127.0.0.1:8080", "127.0.0.1:8080"),
        ("[::1]:9000", "[::1]:9000"),
        ("localhost:8081", "127.0.0.1:8081"),
        ("127.0.0.1:0", "127.0.0.1:0"),
    ] {
        let config = loaded(&server(&format!("listen = \"{written}\"")));
        assert_eq!(config.server.listen.to_string(), written);
        assert_eq!(
            config.server.listen.addr(),
            addr.parse().unwrap(),
            "{written}"
        );
        assert!(config.server.listen.is_loopback(), "{written}");
    }
    let secret = "sk-listen-secret-0123456789";
    for refused in [
        "127.0.0.1",
        "localhost",
        "localhost:",
        "localhost:65536",
        "localhost:+80",
        "LOCALHOST:80",
        "example.test:80",
        "::1:8080",
        "",
        secret,
    ] {
        let text = server(&format!("listen = \"{refused}\""));
        let error = single(&text, ConfigErrorKind::InvalidAddress, 2);
        assert!(error.message.contains("`listen`"), "{error}");
        assert!(!error.message.contains(secret), "{error}");
    }
}

#[test]
fn a_listen_address_can_be_built_in_code() {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
    let listen = Listen::from(addr);

    assert_eq!(listen.addr(), addr);
    assert_eq!(listen.to_string(), "127.0.0.1:0");
    assert_eq!(Listen::parse("127.0.0.1:0"), Some(listen));
    assert!(!Listen::from(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 80))).is_loopback());
}

/// An IPv6 address that maps an IPv4 one is judged as the IPv4 address.
#[test]
fn a_mapped_ipv4_address_is_loopback_when_the_ipv4_address_is() {
    let mapped = |text: &str| Listen::parse(text).unwrap().is_loopback();

    assert!(mapped("[::ffff:127.0.0.1]:8080"));
    assert!(mapped("[::ffff:127.1.2.3]:8080"));
    assert!(!mapped("[::ffff:192.0.2.1]:8080"));
    assert!(!mapped("[::ffff:0.0.0.0]:8080"));
}

#[test]
fn a_misspelt_key_of_a_gateway_table_is_refused() {
    for (text, line) in [
        ("[server]\nlistenn = \"127.0.0.1:1\"\n", 2),
        ("[server.auth]\nenabled = false\nkey = []\n", 3),
        ("[chunking]\nenable = false\n", 2),
        ("[streaming]\nenable = false\n", 2),
    ] {
        let error = single(text, ConfigErrorKind::UnknownKey, line);
        assert!(error.message.contains("expected"), "{error}");
    }
}

/// The settings are for the whole gateway: a chain has no table of them.
#[test]
fn a_chain_has_no_server_or_chunking_table() {
    for table in ["server", "chunking", "streaming", "auth"] {
        let text = format!(
            "[providers.groq]\ncredentials = [\"env:K\"]\n[chains.c]\nkind = \"stt\"\n\
             deadline_ms = 1000\n[[chains.c.steps]]\ntargets = [\"groq/m\"]\n\
             [chains.c.{table}]\nenabled = false\n"
        );
        let error = single(&text, ConfigErrorKind::UnknownKey, 8);
        assert!(error.message.contains(&format!("`{table}`")), "{error}");
    }
}
