//! Loading a configuration file: values, defaults, overrides and secrets.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use config_common::open;

use std::collections::BTreeMap;
use std::time::Duration;

use speakmux_core::config::{
    ChainKind, Config, ConfigErrorKind, FallbackConfig, FallbackOverride, HealthConfig,
    LatencyConfig, ProcessEnv, RetryConfig, RetryOverride, SecretRef, SecretSource, Strategy,
    TargetRef, load,
};

const RECORD_EXAMPLE: &str = include_str!("fixtures/config/record_example.toml");
const OVERRIDES: &str = include_str!("fixtures/config/overrides.toml");

fn record_example() -> Config {
    load(&open(RECORD_EXAMPLE), "config.toml").unwrap()
}

fn overrides() -> Config {
    load(&open(OVERRIDES), "config.toml").unwrap()
}

fn target(provider: &str, model: &str) -> TargetRef {
    TargetRef {
        provider: provider.to_owned(),
        model: model.to_owned(),
    }
}

fn names(credentials: &[SecretRef]) -> Vec<&str> {
    credentials.iter().map(SecretRef::name).collect()
}

fn source(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

/// The record cannot show a file that does not load.
#[test]
fn the_fixture_is_the_example_the_record_shows() {
    let record = include_str!("../../../docs/adr/0005-routing-retries-and-health.md");
    let record = record.replace("\r\n", "\n");
    let (_, after) = record.split_once("### 7. Configuration shape").unwrap();
    let (_, block) = after.split_once("```toml\n").unwrap();
    let (example, _) = block.split_once("```").unwrap();

    assert_eq!(example, RECORD_EXAMPLE.replace("\r\n", "\n"));
}

#[test]
fn record_example_providers() {
    let config = record_example();

    assert_eq!(
        config.providers.keys().collect::<Vec<_>>(),
        ["backup", "groq", "local"]
    );

    let groq = &config.providers["groq"];
    assert_eq!(groq.kind, "groq");
    assert_eq!(groq.base_url, None);
    assert_eq!(names(&groq.credentials), ["GROQ_KEY_1", "GROQ_KEY_2"]);
    assert_eq!(groq.strategy, Strategy::RoundRobin);

    let backup = &config.providers["backup"];
    assert_eq!(backup.kind, "openai_compatible");
    assert_eq!(names(&backup.credentials), ["BACKUP_KEY"]);
    assert_eq!(backup.strategy, Strategy::Ordered);

    let local = &config.providers["local"];
    assert_eq!(local.kind, "openai_compatible");
    assert_eq!(
        local.base_url.as_ref().map(url::Url::as_str),
        Some("http://127.0.0.1:8000/v1")
    );
}

#[test]
fn record_example_chain() {
    let config = record_example();

    assert_eq!(config.chains.keys().collect::<Vec<_>>(), ["default-stt"]);
    let chain = &config.chains["default-stt"];
    assert_eq!(chain.kind, ChainKind::Stt);
    assert_eq!(chain.deadline_ms, 20_000);
    assert_eq!(chain.deadline(), Duration::from_secs(20));
    assert_eq!(chain.steps.len(), 2);

    let first = &chain.steps[0];
    assert_eq!(
        first.targets,
        [
            target("groq", "whisper-large-v3-turbo"),
            target("backup", "whisper-1")
        ]
    );
    assert_eq!(first.strategy, Strategy::Latency);
    assert_eq!(first.deadline_ms, Some(8_000));
    assert_eq!(first.deadline(), Some(Duration::from_secs(8)));

    let second = &chain.steps[1];
    assert_eq!(second.targets, [target("local", "whisper-small")]);
    assert_eq!(second.strategy, Strategy::Ordered);
    assert_eq!(second.deadline_ms, None);
    assert_eq!(second.deadline(), None);

    assert_eq!(chain.retry, RetryOverride::default());
    assert_eq!(
        chain.fallback,
        FallbackOverride {
            on_auth: Some(false),
            ..FallbackOverride::default()
        }
    );
}

#[test]
fn record_example_sections_have_the_written_value_or_the_default() {
    let config = record_example();

    assert_eq!(config.retry, RetryConfig::default());
    assert_eq!(config.fallback, FallbackConfig::default());
    assert_eq!(config.health, HealthConfig::default());
    assert_eq!(config.latency, LatencyConfig::default());
}

#[test]
fn defaults_are_the_numbers_of_the_record() {
    let retry = RetryConfig::default();
    assert!(retry.enabled);
    assert_eq!(retry.max_attempts, 2);
    assert_eq!(retry.base_delay_ms, 250);
    assert_eq!(retry.max_delay_ms, 5_000);
    assert!(retry.honor_retry_after);
    assert_eq!(retry.base_delay(), Duration::from_millis(250));
    assert_eq!(retry.max_delay(), Duration::from_secs(5));

    assert_eq!(
        FallbackConfig::default(),
        FallbackConfig {
            enabled: true,
            on_auth: true,
            on_quota: true,
            on_too_large: true,
            on_unsupported: true,
            on_provider_error: true,
        }
    );

    let health = HealthConfig::default();
    assert!(health.enabled);
    assert_eq!(health.failure_threshold, 3);
    assert_eq!(health.quota_cooldown(), Duration::from_secs(60));
    assert_eq!(health.auth_cooldown(), Duration::from_secs(600));
    assert_eq!(health.failure_cooldown(), Duration::from_secs(30));
    assert_eq!(health.max_cooldown(), Duration::from_secs(300));
    assert_eq!(health.quota_cooldown_ms, 60_000);
    assert_eq!(health.auth_cooldown_ms, 600_000);
    assert_eq!(health.failure_cooldown_ms, 30_000);
    assert_eq!(health.max_cooldown_ms, 300_000);

    assert_eq!(
        LatencyConfig::default(),
        LatencyConfig {
            weight: 0.2,
            explore_one_in: 10,
        }
    );
    assert_eq!(Strategy::default(), Strategy::Ordered);
}

#[test]
fn empty_file_gives_every_default() {
    for text in ["", "\n  \n", "# only a comment\n"] {
        let config = load(&open(text), "config.toml").unwrap();

        assert!(config.providers.is_empty());
        assert!(config.chains.is_empty());
        assert_eq!(config.retry, RetryConfig::default());
        assert_eq!(config.fallback, FallbackConfig::default());
        assert_eq!(config.health, HealthConfig::default());
        assert_eq!(config.latency, LatencyConfig::default());
    }
}

#[test]
fn gateway_sections_keep_the_default_of_each_field_not_written() {
    let config = overrides();

    assert_eq!(
        config.retry,
        RetryConfig {
            max_attempts: 4,
            base_delay_ms: 100,
            ..RetryConfig::default()
        }
    );
    assert_eq!(
        config.fallback,
        FallbackConfig {
            on_quota: false,
            ..FallbackConfig::default()
        }
    );
    assert_eq!(
        config.health,
        HealthConfig {
            enabled: false,
            failure_threshold: 5,
            ..HealthConfig::default()
        }
    );
    assert_eq!(
        config.latency,
        LatencyConfig {
            weight: 0.5,
            ..LatencyConfig::default()
        }
    );
}

#[test]
fn effective_merges_field_by_field() {
    let config = overrides();
    let effective = config.effective("speak").unwrap();

    // The chain sets only `base_delay_ms`; `max_attempts` comes from the
    // gateway and the rest from the defaults.
    assert_eq!(
        effective.retry,
        RetryConfig {
            max_attempts: 4,
            base_delay_ms: 400,
            ..RetryConfig::default()
        }
    );
    assert_eq!(
        effective.fallback,
        FallbackConfig {
            on_auth: false,
            on_quota: false,
            ..FallbackConfig::default()
        }
    );
    assert_eq!(
        effective.health,
        HealthConfig {
            enabled: true,
            quota_cooldown_ms: 1_000,
            failure_threshold: 5,
            ..HealthConfig::default()
        }
    );
    assert_eq!(
        effective.latency,
        LatencyConfig {
            weight: 0.5,
            explore_one_in: 3,
        }
    );
}

#[test]
fn effective_without_overrides_is_the_gateway_value() {
    let config = overrides();
    let effective = config.effective("plain").unwrap();

    assert_eq!(effective.retry, config.retry);
    assert_eq!(effective.fallback, config.fallback);
    assert_eq!(effective.health, config.health);
    assert_eq!(effective.latency, config.latency);
    assert_eq!(config.chains["plain"].kind, ChainKind::Stt);
    assert_eq!(config.chains["speak"].kind, ChainKind::Tts);
}

#[test]
fn effective_overrides_one_section_and_keeps_the_others() {
    let config = record_example();
    let effective = config.effective("default-stt").unwrap();

    assert_eq!(
        effective.fallback,
        FallbackConfig {
            on_auth: false,
            ..FallbackConfig::default()
        }
    );
    assert_eq!(effective.retry, config.retry);
    assert_eq!(effective.health, config.health);
    assert_eq!(effective.latency, config.latency);
}

#[test]
fn effective_of_an_unknown_chain_is_none() {
    assert_eq!(record_example().effective("missing"), None);
}

#[test]
fn a_whole_number_is_accepted_as_weight() {
    let config = load(&open("[latency]\nweight = 1\n"), "config.toml").unwrap();

    assert_eq!(config.latency.weight, 1.0);
}

#[test]
fn a_model_name_may_contain_a_slash() {
    let text = "[providers.host]\ncredentials = [\"env:HOST_KEY\"]\n\
                [chains.c]\nkind = \"stt\"\ndeadline_ms = 1000\n\
                [[chains.c.steps]]\ntargets = [\"host/openai/whisper-large-v3\"]\n";
    let config = load(&open(text), "config.toml").unwrap();

    let found = &config.chains["c"].steps[0].targets[0];
    assert_eq!(*found, target("host", "openai/whisper-large-v3"));
    assert_eq!(found.to_string(), "host/openai/whisper-large-v3");
}

#[test]
fn strategy_and_chain_kind_names() {
    assert_eq!(
        Strategy::ALL.map(Strategy::name),
        ["ordered", "round_robin", "latency"]
    );
    assert_eq!(ChainKind::ALL.map(ChainKind::name), ["stt", "tts"]);
    assert_eq!(Strategy::RoundRobin.to_string(), "round_robin");
    assert_eq!(ChainKind::Tts.to_string(), "tts");
}

#[test]
fn debug_of_a_config_shows_the_reference_only() {
    let debug = format!("{:?}", record_example());

    assert!(debug.contains("env:GROQ_KEY_1"), "{debug}");
    assert!(debug.contains("env:GROQ_KEY_2"), "{debug}");
    assert!(debug.contains("env:BACKUP_KEY"), "{debug}");
}

#[test]
fn secret_ref_accepts_only_an_environment_reference() {
    let reference = SecretRef::parse("env:GROQ_KEY_1").unwrap();
    assert_eq!(reference.name(), "GROQ_KEY_1");
    assert_eq!(format!("{reference}"), "env:GROQ_KEY_1");
    assert_eq!(format!("{reference:?}"), "env:GROQ_KEY_1");
    assert!(SecretRef::parse("env:_private").is_some());

    for bad in [
        "",
        "env:",
        "GROQ_KEY",
        "env:1KEY",
        "env:GROQ-KEY",
        "env:GROQ KEY",
        "env: GROQ_KEY",
        "ENV:GROQ_KEY",
        "file:GROQ_KEY",
        "gsk_0123456789abcdef",
    ] {
        assert_eq!(SecretRef::parse(bad), None, "{bad:?}");
    }
}

#[test]
fn resolve_reads_the_named_variable() {
    let reference = SecretRef::parse("env:GROQ_KEY").unwrap();
    let env = source(&[("GROQ_KEY", " secret-value\n"), ("OTHER", "other-value")]);

    let credential = reference.resolve(&env).unwrap();

    assert_eq!(credential.expose(), "secret-value");
    assert!(!format!("{credential:?}").contains("secret-value"));
    assert_eq!(format!("{reference:?}"), "env:GROQ_KEY");
}

#[test]
fn resolve_fails_when_the_variable_is_unset_or_empty() {
    let reference = SecretRef::parse("env:GROQ_KEY").unwrap();

    for env in [
        source(&[]),
        source(&[("GROQ_KEY", "")]),
        source(&[("GROQ_KEY", "  \n")]),
        source(&[("OTHER", "other-value")]),
    ] {
        let error = reference.resolve(&env).unwrap_err();

        assert_eq!(error.kind, ConfigErrorKind::SecretNotSet);
        assert_eq!(error.file, None);
        assert_eq!(error.position, None);
        assert!(error.message.contains("GROQ_KEY"), "{error}");
        assert!(!error.message.contains("other-value"), "{error}");
        assert_eq!(error.to_string(), error.message);
    }
}

#[test]
fn process_env_reports_an_unset_variable() {
    // A name no environment sets, so the test does not depend on the machine.
    let name = "SPEAKMUX_TEST_VARIABLE_THAT_IS_NEVER_SET";

    assert_eq!(ProcessEnv.get(name), None);
}
