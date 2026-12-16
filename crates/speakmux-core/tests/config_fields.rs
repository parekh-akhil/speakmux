//! What a report on a configuration reads: the fields of each routing
//! section by the names the file uses, the fields a chain sets, and where a
//! provider entry is written.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use speakmux_core::config::{
    ChainKind, FallbackConfig, FallbackOverride, HealthConfig, HealthOverride, LatencyConfig,
    LatencyOverride, Position, RetryConfig, RetryOverride, load, model_positions,
    provider_positions, target_positions,
};

fn owned(fields: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    fields
        .iter()
        .map(|(name, value)| (*name, (*value).to_owned()))
        .collect()
}

#[test]
fn the_fields_of_each_section_have_the_names_and_the_defaults_of_the_file() {
    assert_eq!(
        RetryConfig::default().fields(),
        owned(&[
            ("enabled", "true"),
            ("max_attempts", "2"),
            ("base_delay_ms", "250"),
            ("max_delay_ms", "5000"),
            ("honor_retry_after", "true"),
        ])
    );
    assert_eq!(
        FallbackConfig::default().fields(),
        owned(&[
            ("enabled", "true"),
            ("on_auth", "true"),
            ("on_quota", "true"),
            ("on_too_large", "true"),
            ("on_unsupported", "true"),
            ("on_provider_error", "true"),
        ])
    );
    assert_eq!(
        HealthConfig::default().fields(),
        owned(&[
            ("enabled", "true"),
            ("quota_cooldown_ms", "60000"),
            ("auth_cooldown_ms", "600000"),
            ("failure_threshold", "3"),
            ("failure_cooldown_ms", "30000"),
            ("max_cooldown_ms", "300000"),
        ])
    );
    assert_eq!(
        LatencyConfig::default().fields(),
        owned(&[("weight", "0.2"), ("explore_one_in", "10")])
    );
}

#[test]
fn the_fields_show_the_values_a_file_set() {
    let text = "[retry]\nenabled = false\nmax_attempts = 7\n\n[latency]\nweight = 1.0\n";
    let config = load(text, "config.toml").unwrap();

    let retry = config.retry.fields();
    assert_eq!(retry[0], ("enabled", "false".to_owned()));
    assert_eq!(retry[1], ("max_attempts", "7".to_owned()));
    // A fraction reads as a fraction, as the file wrote it.
    assert_eq!(config.latency.fields()[0], ("weight", "1.0".to_owned()));
    let latency = LatencyConfig {
        weight: 0.25,
        explore_one_in: 4,
    };
    assert_eq!(latency.fields()[0], ("weight", "0.25".to_owned()));
    for (name, value) in latency.fields() {
        let written = format!("[latency]\n{name} = {value}\n");
        assert!(load(&written, "config.toml").is_ok(), "{written}");
    }
    // Every name of a section is a key the file accepts.
    for (name, value) in retry {
        let written = format!("[retry]\n{name} = {value}\n");
        assert!(load(&written, "config.toml").is_ok(), "{written}");
    }
}

#[test]
fn an_override_names_the_fields_it_sets() {
    assert!(RetryOverride::default().set().is_empty());
    assert!(FallbackOverride::default().set().is_empty());
    assert!(HealthOverride::default().set().is_empty());
    assert!(LatencyOverride::default().set().is_empty());

    let retry = RetryOverride {
        max_delay_ms: Some(5_000),
        enabled: Some(true),
        ..RetryOverride::default()
    };
    assert_eq!(retry.set(), ["enabled", "max_delay_ms"]);

    let text = "[providers.p]\ncredentials = [\"env:A\"]\n\n[chains.c]\nkind = \"stt\"\n\
                deadline_ms = 10\n\n[[chains.c.steps]]\ntargets = [\"p/m\"]\n\n\
                [chains.c.fallback]\non_auth = false\n\n[chains.c.health]\n\
                failure_threshold = 3\nenabled = true\n";
    let config = load(text, "config.toml").unwrap();
    let chain = &config.chains["c"];
    assert_eq!(chain.fallback.set(), ["on_auth"]);
    assert_eq!(chain.health.set(), ["enabled", "failure_threshold"]);
    assert!(chain.retry.set().is_empty());
    assert!(chain.latency.set().is_empty());
}

#[test]
fn a_provider_entry_is_found_where_its_name_is_written() {
    let text = "[retry]\nenabled = true\n\n[providers.groq]\ncredentials = [\"env:A\"]\n\n\
                [providers]\nlocal = { credentials = [\"env:B\"] }\n";

    let positions = provider_positions(text);

    assert_eq!(positions.len(), 2);
    assert_eq!(
        positions["groq"],
        Position {
            line: 4,
            column: 12
        }
    );
    assert_eq!(positions["local"], Position { line: 8, column: 1 });
    // A byte-order mark is not counted, as in the errors of `load`.
    let marked = format!(
        "\u{feff}{}",
        "[providers.groq]\ncredentials = [\"env:A\"]\n"
    );
    assert_eq!(
        provider_positions(&marked)["groq"],
        Position {
            line: 1,
            column: 12
        }
    );
}

#[test]
fn a_target_is_found_where_it_is_written() {
    let text = "[providers.groq]\ncredentials = [\"env:A\"]\n\n[chains.b]\nkind = \"stt\"\n\
                deadline_ms = 1000\n\n[[chains.b.steps]]\ntargets = [\"groq/m\", \"groq/n\"]\n\n\
                [[chains.b.steps]]\ntargets = [\n  \"groq/o\",\n]\n\n[chains.a]\nkind = \"tts\"\n\
                deadline_ms = 1000\nsteps = [{ targets = [\"groq/v\"] }]\n";
    let at = |line, column| Position { line, column };

    let positions = target_positions(text);

    assert_eq!(positions.len(), 2);
    assert_eq!(
        positions["b"],
        [vec![at(9, 12), at(9, 22)], vec![at(13, 3)]]
    );
    assert_eq!(positions["a"], [vec![at(19, 23)]]);
    // The places are those of the loaded configuration.
    let config = load(text, "config.toml").unwrap();
    for (name, chain) in &config.chains {
        let counts: Vec<usize> = chain.steps.iter().map(|step| step.targets.len()).collect();
        let found: Vec<usize> = positions[name].iter().map(Vec::len).collect();
        assert_eq!(counts, found, "{name}");
    }
    // A byte-order mark is not counted, as in the errors of `load`.
    let marked = format!("\u{feff}{text}");
    assert_eq!(target_positions(&marked), positions);
}

#[test]
fn a_file_that_cannot_be_read_has_no_target_positions() {
    assert!(target_positions("").is_empty());
    assert!(target_positions("[chains.c").is_empty());
    assert!(target_positions("[chains.c]\nnot_a_key = 1\n").is_empty());
    // A chain without steps, and a step without targets, have none.
    let positions = target_positions("[chains.c]\nkind = \"stt\"\n\n[[chains.c.steps]]\n");
    assert_eq!(positions["c"], [Vec::new()]);
}

#[test]
fn a_file_that_cannot_be_read_has_no_provider_positions() {
    assert!(provider_positions("").is_empty());
    assert!(provider_positions("[providers.groq").is_empty());
    assert!(provider_positions("[providers.groq]\nnot_a_key = 1\n").is_empty());
}

#[test]
fn a_model_of_an_entry_is_found_where_it_is_written() {
    let text = "[providers.a]\ncredentials = [\"env:K\"]\nstt_models = [\"m\", \"org/n\"]\n\
                tts_models = [\"v\"]\n\n[providers.b]\ncredentials = [\"env:K\"]\n";

    let stt = model_positions(text, ChainKind::Stt);
    let tts = model_positions(text, ChainKind::Tts);

    let at = |line, column| Position { line, column };
    assert_eq!(stt["a"], [at(3, 15), at(3, 20)]);
    assert_eq!(tts["a"], [at(4, 15)]);
    assert!(stt["b"].is_empty() && tts["b"].is_empty());
    assert!(model_positions("[providers.a]\nstt_models = 1\n", ChainKind::Stt).is_empty());
}
