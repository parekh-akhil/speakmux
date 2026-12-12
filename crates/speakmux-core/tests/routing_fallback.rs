//! The fallback rule: after which errors a chain moves on to its next
//! target, with one switch per group of errors.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_kinds;

use std::time::Duration;

use routing_kinds::kinds;
use speakmux_core::config::{FallbackConfig, load};
use speakmux_core::routing::fallback::{FallbackRule, Group, Outcome, group};
use speakmux_core::speech::{ErrorKind, ProviderError};

/// The group each kind belongs to. `InvalidRequest` has none. The match has
/// no arm for "any other kind", so a kind that is added does not compile
/// here until it has a group.
fn belongs_to(kind: ErrorKind) -> Option<Group> {
    match kind {
        ErrorKind::Auth => Some(Group::Auth),
        ErrorKind::Quota => Some(Group::Quota),
        ErrorKind::InputTooLarge => Some(Group::TooLarge),
        ErrorKind::UnsupportedCapability
        | ErrorKind::UnsupportedLanguage
        | ErrorKind::UnsupportedFormat => Some(Group::Unsupported),
        ErrorKind::Timeout
        | ErrorKind::Transport
        | ErrorKind::InvalidResponse
        | ErrorKind::Upstream => Some(Group::ProviderError),
        ErrorKind::InvalidRequest => None,
    }
}

/// Every error kind with the group it belongs to: one row for each kind,
/// built from the list of all kinds, so the table cannot be a row short.
fn table() -> Vec<(ErrorKind, Option<Group>)> {
    kinds()
        .into_iter()
        .map(|kind| (kind, belongs_to(kind)))
        .collect()
}

/// Every group with the name of its switch.
const GROUPS: [(Group, &str); 5] = [
    (Group::Auth, "on_auth"),
    (Group::Quota, "on_quota"),
    (Group::TooLarge, "on_too_large"),
    (Group::Unsupported, "on_unsupported"),
    (Group::ProviderError, "on_provider_error"),
];

/// The place of each group in `GROUPS`. The match has no arm for "any other
/// group", so a group that is added does not compile here until it has a
/// place.
fn place(group: Group) -> usize {
    match group {
        Group::Auth => 0,
        Group::Quota => 1,
        Group::TooLarge => 2,
        Group::Unsupported => 3,
        Group::ProviderError => 4,
    }
}

fn error(kind: ErrorKind) -> ProviderError {
    ProviderError::new(kind, "upstream said no")
}

/// The configuration with every switch on, whatever the defaults are.
fn all_on() -> FallbackConfig {
    FallbackConfig {
        enabled: true,
        on_auth: true,
        on_quota: true,
        on_too_large: true,
        on_unsupported: true,
        on_provider_error: true,
    }
}

/// `all_on` with the switch of `group` off.
fn without(group: Group) -> FallbackConfig {
    let on = all_on();
    match group {
        Group::Auth => FallbackConfig {
            on_auth: false,
            ..on
        },
        Group::Quota => FallbackConfig {
            on_quota: false,
            ..on
        },
        Group::TooLarge => FallbackConfig {
            on_too_large: false,
            ..on
        },
        Group::Unsupported => FallbackConfig {
            on_unsupported: false,
            ..on
        },
        Group::ProviderError => FallbackConfig {
            on_provider_error: false,
            ..on
        },
    }
}

#[test]
fn the_tables_list_every_kind_and_every_group_once() {
    let table = table();
    assert_eq!(table.len(), kinds().len());
    for (place, (kind, _)) in table.iter().enumerate() {
        let twice = table[..place].iter().any(|(earlier, _)| earlier == kind);
        assert!(!twice, "{kind:?} has two rows");
    }
    assert_eq!(
        table.len(),
        11,
        "the kinds this table was last read against"
    );
    let without_a_group: Vec<_> = table.iter().filter(|(_, group)| group.is_none()).collect();
    assert_eq!(without_a_group, [&(ErrorKind::InvalidRequest, None)]);

    let places: Vec<_> = GROUPS.iter().map(|(group, _)| place(*group)).collect();
    assert_eq!(places, (0..GROUPS.len()).collect::<Vec<_>>());
    for (group, _) in GROUPS {
        let used = table.iter().any(|(_, of_kind)| *of_kind == Some(group));
        assert!(used, "no kind belongs to {group:?}");
    }
}

#[test]
fn every_kind_belongs_to_its_group() {
    for (kind, expected) in table() {
        assert_eq!(group(kind), expected, "{kind:?}");
    }
}

#[test]
fn every_group_names_its_switch() {
    for (group, field) in GROUPS {
        assert_eq!(group.field(), field);
    }
}

#[test]
fn with_every_group_on_only_an_invalid_request_stops() {
    let rule = FallbackRule::new(&all_on());

    for (kind, _) in table() {
        let expected = if kind == ErrorKind::InvalidRequest {
            Outcome::Stop
        } else {
            Outcome::MoveOn
        };
        assert_eq!(rule.after(&error(kind)), expected, "{kind:?}");
    }
    assert_eq!(
        FallbackRule::new(&FallbackConfig::default()).after(&error(ErrorKind::InvalidRequest)),
        Outcome::Stop
    );
}

#[test]
fn a_group_switched_off_alone_stops_its_kinds_and_no_others() {
    for (off, _) in GROUPS {
        let rule = FallbackRule::new(&without(off));

        for (kind, belongs_to) in table() {
            let expected = match belongs_to {
                Some(group) if group != off => Outcome::MoveOn,
                Some(_) | None => Outcome::Stop,
            };
            assert_eq!(rule.after(&error(kind)), expected, "{off:?} off, {kind:?}");
        }
    }
}

#[test]
fn the_switch_a_group_names_is_the_one_the_file_sets() {
    for (off, _) in GROUPS {
        let text = format!("[fallback]\n{} = false\n", off.field());
        let config = load(&text, "config.toml").unwrap();
        let rule = FallbackRule::new(&config.fallback);

        assert_eq!(config.fallback, without(off), "{off:?}");
        for (kind, belongs_to) in table() {
            let stops = belongs_to.is_none_or(|group| group == off);
            assert_eq!(rule.after(&error(kind)) == Outcome::Stop, stops);
        }
    }
}

#[test]
fn a_disabled_rule_stops_after_every_error() {
    let rule = FallbackRule::new(&FallbackConfig {
        enabled: false,
        ..all_on()
    });

    for (kind, _) in table() {
        assert_eq!(rule.after(&error(kind)), Outcome::Stop, "{kind:?}");
    }
    assert_eq!(
        rule.after(&error(ErrorKind::Upstream).with_status(503)),
        Outcome::Stop
    );
}

#[test]
fn an_upstream_error_moves_on_whatever_its_status() {
    let rule = FallbackRule::new(&all_on());
    let upstream = || error(ErrorKind::Upstream);

    assert_eq!(rule.after(&upstream()), Outcome::MoveOn);
    for status in [400, 404, 499, 500, 503] {
        assert_eq!(
            rule.after(&upstream().with_status(status)),
            Outcome::MoveOn,
            "{status}"
        );
    }

    let off = FallbackRule::new(&without(Group::ProviderError));
    assert_eq!(off.after(&upstream()), Outcome::Stop);
    for status in [400, 500] {
        assert_eq!(off.after(&upstream().with_status(status)), Outcome::Stop);
    }
}

#[test]
fn only_the_kind_of_an_error_decides() {
    let rule = FallbackRule::new(&all_on());
    let wait = Duration::from_secs(30);

    let quota = error(ErrorKind::Quota)
        .with_status(429)
        .with_retry_after(wait);
    assert_eq!(rule.after(&quota), Outcome::MoveOn);
    let payment_required = error(ErrorKind::Quota).with_status(402);
    assert_eq!(rule.after(&payment_required), Outcome::MoveOn);
    let malformed = error(ErrorKind::InvalidRequest)
        .with_status(503)
        .with_retry_after(wait);
    assert_eq!(rule.after(&malformed), Outcome::Stop);
}

#[test]
fn a_rule_copies_what_it_needs_from_the_configuration() {
    let rule = {
        let config = without(Group::Auth);
        FallbackRule::new(&config)
    };
    let copy = rule;

    assert_eq!(rule.after(&error(ErrorKind::Auth)), Outcome::Stop);
    assert_eq!(copy, rule);
}
