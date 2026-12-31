//! The gateway's settings in the report, and its last lines on the
//! variables.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::tests::{DEFAULT_SCRIPTS, SECRET, block, report_of, set, small};

/// The line on the variables names each once; the last line counts every
/// credential and gateway key `serve` would miss, so a variable two
/// entries share counts twice there.
#[test]
fn the_variables_are_counted_once_and_what_serve_misses_by_its_references() {
    let text = "[providers.a]\nkind = \"groq\"\ncredentials = [\"env:SHARED\", \"env:ONLY_A\"]\n\n\
                [providers.b]\nkind = \"groq\"\ncredentials = [\"env:SHARED\"]\n";

    assert!(report_of(text, &set(&[])).ends_with(
        "Environment variables not set (2 of 2): ONLY_A, SHARED\n`serve` will refuse to start \
         while the variables of 3 gateway keys and credentials are not set.\n"
    ));
    assert!(report_of(text, &set(&["SHARED"])).ends_with(
        "\n`serve` will refuse to start while the variable of 1 gateway key or credential is \
         not set.\n"
    ));
    assert!(
        report_of(text, &set(&["SHARED", "ONLY_A"]))
            .ends_with("\n\nEnvironment variables: all 2 are set\n")
    );
    assert!(report_of("", &set(&[])).ends_with("\n\nEnvironment variables: none referenced\n"));
}

/// Nothing written: authentication is on and lists no key, every other
/// value is the default and has no mark.
#[test]
fn the_default_gateway_settings_follow_the_chains_unmarked() {
    let report = report_of(&small(""), &set(&[]));

    assert_eq!(
        block(&report, "Gateway settings"),
        ["Gateway settings"],
        "a blank line follows the heading"
    );
    assert_eq!(
        block(&report, "[server]"),
        [
            "[server]",
            "listen = \"127.0.0.1:8080\"",
            "max_request_bytes = 26214400",
            "default_speech_format = \"wav\"",
            "direct_deadline_ms = 30000",
            "header_read_timeout_ms = 10000",
            "body_read_timeout_ms = 60000",
            "write_timeout_ms = 60000",
            "shutdown_grace_ms = 10000",
            "max_connections = 1024",
            "log_provider_messages = false",
            "[server.auth]",
            "enabled = true",
            "keys = []",
            "no key is listed: an app is served only with an access key made on the web page \
             (Access keys)",
            "[chunking]",
            "enabled = true",
            "max_pieces = 32",
            "[streaming]",
            "enabled = true",
            "idle_timeout_ms = 15000",
            "max_sessions = 20",
            "max_session_seconds = 3600",
            "client_idle_seconds = 60",
            "[admin]",
            "allow_remote = false",
            "[store]",
            "path = \"speakmux.db\"",
            "[usage]",
            "enabled = true",
            "retention_days = 90",
            "inr_per_usd = 92.37",
            "[local]",
            "models_dir = \"models\"",
            "threads = 0",
            "keep_loaded_minutes = 10",
            "[billing]",
            "deepgram = true",
            "[prices] (0)",
            "[proxies] (0)",
            "[network]",
            "proxy not set: a proxy the environment names is used",
            "[metrics]",
            "enabled = false",
            "[telemetry]",
            "enabled = false",
            "[voices]",
            "enabled = true",
            "aliases (0)",
            "[language]",
            "detect = true",
            "enforce = true",
            "min_share_percent = 20",
            DEFAULT_SCRIPTS,
        ]
    );
}

#[test]
fn authentication_off_marks_the_keys_as_not_used() {
    let report = report_of(&small("[server.auth]\nenabled = false\n"), &set(&[]));

    let auth = block(&report, "[server]");
    assert_eq!(
        auth[11..14],
        [
            "[server.auth]  (disabled: its other fields are not used)",
            "enabled = false  (default true)",
            "keys = []",
        ]
    );
}

#[test]
fn a_gateway_value_that_is_not_the_default_is_marked_and_each_key_says_if_it_is_set() {
    let more = "[server]\nlisten = \"[::1]:9000\"\ndefault_speech_format = \"pcm\"\n\
                log_provider_messages = true\n\n[server.auth]\n\
                keys = [\"env:GATEWAY_A\", \"env:GATEWAY_B\"]\n\n[chunking]\nenabled = false\nmax_pieces = 4\n\n[streaming]\nidle_timeout_ms = 5000\n\n\
                [admin]\nallow_remote = true\n\n[store]\npath = \"/var/lib/speakmux/gateway.db\"\n\n\
                [usage]\nenabled = false\nretention_days = 30\n";

    let report = report_of(&small(more), &set(&["GATEWAY_B"]));

    assert_eq!(
        block(&report, "[server]"),
        [
            "[server]",
            "listen = \"[::1]:9000\"  (default \"127.0.0.1:8080\")",
            "max_request_bytes = 26214400",
            "default_speech_format = \"pcm\"  (default \"wav\")",
            "direct_deadline_ms = 30000",
            "header_read_timeout_ms = 10000",
            "body_read_timeout_ms = 60000",
            "write_timeout_ms = 60000",
            "shutdown_grace_ms = 10000",
            "max_connections = 1024",
            "log_provider_messages = true  (default false)",
            "[server.auth]",
            "enabled = true",
            "keys = [\"env:GATEWAY_A\", \"env:GATEWAY_B\"]  (default [])",
            "env:GATEWAY_A is not set",
            "env:GATEWAY_B is set",
            "[chunking]  (disabled: its other fields are not used)",
            "enabled = false  (default true)",
            "max_pieces = 4  (default 32)",
            "[streaming]",
            "enabled = true",
            "idle_timeout_ms = 5000  (default 15000)",
            "max_sessions = 20",
            "max_session_seconds = 3600",
            "client_idle_seconds = 60",
            "[admin]",
            "allow_remote = true  (default false)",
            "[store]",
            "path = \"/var/lib/speakmux/gateway.db\"  (default \"speakmux.db\")",
            "[usage]  (disabled: its other fields are not used)",
            "enabled = false  (default true)",
            "retention_days = 30  (default 90)",
            "inr_per_usd = 92.37",
            "[local]",
            "models_dir = \"models\"",
            "threads = 0",
            "keep_loaded_minutes = 10",
            "[billing]",
            "deepgram = true",
            "[prices] (0)",
            "[proxies] (0)",
            "[network]",
            "proxy not set: a proxy the environment names is used",
            "[metrics]",
            "enabled = false",
            "[telemetry]",
            "enabled = false",
            "[voices]",
            "enabled = true",
            "aliases (0)",
            "[language]",
            "detect = true",
            "enforce = true",
            "min_share_percent = 20",
            DEFAULT_SCRIPTS,
        ]
    );
    assert!(report.ends_with(
        "Environment variables not set (2 of 3): GATEWAY_A, KEY_A\n`serve` will refuse to start \
         while the variables of 2 gateway keys and credentials are not set.\n"
    ));
    assert!(!report.contains(SECRET));
}

#[test]
fn billing_off_is_marked_and_each_price_is_listed_under_its_target() {
    let more = "[billing]\ndeepgram = false\n\n\
                [prices.\"groq/whisper-large-v3\"]\nunit = \"usd_per_audio_hour\"\namount = 0.12\n\
                min_billed_seconds = 10\nas_of = \"2026-12-21\"\n\n\
                [prices.\"groq/canopylabs/orpheus-v1-english\"]\nunit = \"usd_per_million_tokens\"\n\
                tokens = { text_in = 0.5, audio_out = 10.0 }\nas_of = \"2026-12-20\"\n";

    let report = report_of(&small(more), &set(&[]));

    let block = block(&report, "[server]");
    let at = block.iter().position(|line| *line == "[billing]").unwrap();
    assert_eq!(
        block[at..at + 5],
        [
            "[billing]",
            "deepgram = false  (default true)",
            "[prices] (2)",
            "\"groq/canopylabs/orpheus-v1-english\": unit = \"usd_per_million_tokens\", \
             tokens.text_in = 0.5, tokens.audio_out = 10, as_of = \"2026-12-20\"",
            "\"groq/whisper-large-v3\": unit = \"usd_per_audio_hour\", amount = 0.12, \
             min_billed_seconds = 10, as_of = \"2026-12-21\"",
        ]
    );
}

/// An agent is shown with who listens, answers and speaks, and nothing the
/// owner tells the language model.
#[test]
fn a_voice_agent_is_shown_without_its_instructions_or_its_key() {
    let text = small(&format!(
        "[agents.helper]\nlisten = \"groq/whisper-large-v3\"\nspeak = \"groq/{SECRET}\"\n\
         voice = \"troy\"\ninstructions = \"zq-owner\"\n\
         llm = {{ base_url = \"https://llm.example/v1\", model = \"m-1\", key = \"env:LLM\" }}\n"
    ));
    let report = report_of(&text, &set(&["LLM"]));

    assert!(report.contains("\nVoice agents (1)\n"), "{report}");
    assert_eq!(
        block(&report, "helper"),
        [
            "helper",
            "listen = \"groq/whisper-large-v3\"",
            "speak = \"groq/(a model not shown because it may be a secret)\"",
            "voice = \"troy\"",
            "instructions (8 characters, not shown)",
            "llm.base_url = \"https://llm.example/v1\"",
            "llm.model = \"m-1\"",
            "llm.key env:LLM is set",
        ]
    );
    assert!(!report.contains("zq-owner") && !report.contains(SECRET));
    assert!(!report_of(&small(""), &set(&[])).contains("Voice agents"));
}
