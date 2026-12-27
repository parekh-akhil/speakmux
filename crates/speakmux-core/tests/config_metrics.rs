//! `[metrics]` and `[metrics.otlp]`: the owner's own monitoring.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use std::collections::BTreeMap;

use config_common::{errors, single};
use speakmux_core::config::edit::{Change, apply};
use speakmux_core::config::{
    Config, ConfigErrorKind, MetricsConfig, ProxyRoute, SecretRef, Temporality, load,
};

fn loaded(text: &str) -> Config {
    load(text, "config.toml").unwrap()
}

fn unset() -> BTreeMap<String, String> {
    BTreeMap::new()
}

#[test]
fn it_is_off_and_sends_nothing_until_the_file_says_so() {
    let config = loaded("");

    assert_eq!(config.metrics, MetricsConfig::default());
    assert!(!config.metrics.enabled);
    assert_eq!(config.metrics.otlp, None);
    assert_eq!(config.metrics.fields(), [("enabled", "false".to_owned())]);
}

#[test]
fn every_field_is_read_and_shown_without_a_secret() {
    let config = loaded(
        "[metrics]\nenabled = true\nkey = \"env:METRICS\"\n\
         [metrics.otlp]\nendpoint = \"https://otlp.example/base/\"\n\
         headers = { \"Api-Key\" = \"secret:MONITORING\" }\ninterval_seconds = 5\n\
         temporality = \"delta\"\nproxy = \"direct\"\n",
    );

    let otlp = config.metrics.otlp.clone().unwrap();
    assert_eq!(
        otlp.address().as_str(),
        "https://otlp.example/base/v1/metrics"
    );
    assert_eq!(otlp.temporality, Temporality::Delta);
    assert_eq!(config.route_of_otlp(&otlp), ProxyRoute::Direct);
    assert_eq!(
        config.metrics.fields(),
        [
            ("enabled", "true"),
            ("key", "\"env:METRICS\""),
            ("otlp.endpoint", "\"https://otlp.example/base/\""),
            ("otlp.headers", "{ \"api-key\" = \"secret:MONITORING\" }"),
            ("otlp.interval_seconds", "5"),
            ("otlp.temporality", "\"delta\""),
            ("otlp.proxy", "\"direct\""),
        ]
        .map(|(name, value)| (name, value.to_owned()))
    );
}

#[test]
fn the_path_of_a_collector_is_added_once() {
    for (written, sent) in [
        ("http://127.0.0.1:4318", "http://127.0.0.1:4318/v1/metrics"),
        ("http://127.0.0.1:4318/", "http://127.0.0.1:4318/v1/metrics"),
        (
            "https://a.example/v1/metrics",
            "https://a.example/v1/metrics",
        ),
    ] {
        let config = loaded(&format!("[metrics.otlp]\nendpoint = \"{written}\"\n"));
        assert_eq!(config.metrics.otlp.unwrap().address().as_str(), sent);
    }
}

#[test]
fn what_is_written_wrong_is_refused_and_a_key_is_not_repeated() {
    let otlp = |line: &str| format!("[metrics.otlp]\nendpoint = \"http://a.example\"\n{line}\n");
    let cases = [
        (
            "[metrics]\nkey = \"zq-key\"\n".to_owned(),
            ConfigErrorKind::InvalidSecretRef,
            2,
        ),
        (
            "[metrics.otlp]\ninterval_seconds = 60\n".to_owned(),
            ConfigErrorKind::MissingKey,
            1,
        ),
        (
            otlp("headers = { a = \"zq-key\" }"),
            ConfigErrorKind::InvalidSecretRef,
            3,
        ),
        (
            otlp("headers = { \"zq key\" = \"env:K\" }"),
            ConfigErrorKind::InvalidName,
            3,
        ),
        (
            otlp("headers = { Host = \"env:K\" }"),
            ConfigErrorKind::InvalidName,
            3,
        ),
        (
            otlp("headers = { a = \"env:K\", A = \"env:K\" }"),
            ConfigErrorKind::Duplicate,
            3,
        ),
        (otlp("interval_seconds = 4"), ConfigErrorKind::OutOfRange, 3),
        (
            otlp("interval_seconds = 3601"),
            ConfigErrorKind::OutOfRange,
            3,
        ),
        (
            otlp("temporality = \"zq-key\""),
            ConfigErrorKind::UnknownTemporality,
            3,
        ),
        (otlp("proxy = \"office\""), ConfigErrorKind::UnknownProxy, 3),
    ];
    for (text, kind, line) in cases {
        let error = single(&text, kind, line);
        assert!(!error.message.contains("zq"), "{error}");
    }
    for endpoint in [
        "a.example",
        "ftp://a.example",
        "https://zq@a.example",
        "https://a.example?key=zq",
        "https://a.example#zq",
    ] {
        let text = format!("[metrics.otlp]\nendpoint = \"{endpoint}\"\n");
        let error = single(&text, ConfigErrorKind::InvalidUrl, 2);
        assert!(!error.message.contains("zq"), "{error}");
    }
    assert_eq!(errors("[metrics]\npath = \"/x\"\n").len(), 1);
}

#[test]
fn its_secrets_are_needed_only_while_it_is_on() {
    let text = |on: bool| {
        format!(
            "[server.auth]\nenabled = false\n[metrics]\nenabled = {on}\nkey = \"env:A\"\n\
             [metrics.otlp]\nendpoint = \"http://a.example\"\nheaders = {{ x = \"env:B\" }}\n"
        )
    };
    let problems = |text: &str| {
        let problems = loaded(text).serving_problems(text, "config.toml", &unset());
        problems
            .into_iter()
            .map(|problem| (problem.kind, problem.message))
            .collect::<Vec<_>>()
    };

    assert_eq!(problems(&text(false)), []);
    assert!(loaded(&text(false)).environment_variables().is_empty());

    let kind = ConfigErrorKind::SecretNotSet;
    let missing = |name: &str| format!("environment variable `{name}` is not set or is empty");
    assert_eq!(
        problems(&text(true)),
        [
            (kind, format!("`key` of `[metrics]`: {}", missing("A"))),
            (
                kind,
                format!("header `x` of `[metrics.otlp]`: {}", missing("B"))
            ),
        ]
    );
    let on = loaded(&text(true));
    assert_eq!(
        on.environment_variables().into_iter().collect::<Vec<_>>(),
        ["A", "B"]
    );
}

#[test]
fn a_switch_and_a_key_are_written_in_place() {
    let on = |text: &str, on: bool| apply(text, &[Change::Metrics { on }]).unwrap();
    let file = "[usage] # mine\nenabled = true\n";

    let turned_on = on(file, true);
    assert_eq!(turned_on, format!("{file}\n[metrics]\nenabled = true\n"));
    assert!(loaded(&turned_on).metrics.enabled);
    let kept = turned_on.replace("enabled = true\n", "enabled = true # why\n");
    assert!(on(&kept, false).ends_with("[metrics]\nenabled = false # why\n"));

    let key = SecretRef::parse("secret:METRICS_KEY");
    let with_key = apply(&turned_on, &[Change::MetricsKey { key }]).unwrap();
    assert_eq!(
        with_key,
        format!("{turned_on}key = \"secret:METRICS_KEY\"\n")
    );
    let without = apply(&with_key, &[Change::MetricsKey { key: None }]).unwrap();
    assert_eq!(without, turned_on);
}

#[test]
fn an_imported_variable_and_a_removed_proxy_are_found_here_too() {
    let text = "[proxies.office]\nurl = \"http://p.example\"\n\
                [metrics]\nkey = \"env:K\"\n\
                [metrics.otlp]\nendpoint = \"http://a.example\"\nheaders = { x = \"env:K\" }\n\
                proxy = \"office\"\n";
    let name = "K".to_owned();
    assert_eq!(
        apply(text, &[Change::ImportKey { name }]).unwrap(),
        text.replace("env:K", "secret:K")
    );
    let name = "office".to_owned();
    let error = apply(text, &[Change::RemoveProxy { name }]).unwrap_err();
    assert!(error.to_string().contains("`[metrics.otlp]`"), "{error}");
}
