//! The fallback rule: after which errors a chain moves on to its next
//! target, with one switch per group of errors.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod config_common;

use config_common::open;

mod routing_kinds;

use std::time::Duration;

use routing_kinds::kinds;
use speakmux_core::config::{FallbackConfig, load};
use speakmux_core::routing::fallback::{FallbackRule, Group, Outcome, group};
use speakmux_core::speech::{ErrorKind, ProviderError};

/// The status of an answer that says the provider does not know what was
/// asked for.
const NOT_FOUND: u16 = 404;

/// The group each kind belongs to. `InvalidRequest` has none, except with
/// status 404. The match has no arm for "any other kind", so a kind that is
/// added does not compile here until it has a group.
fn belongs_to(kind: ErrorKind, status: Option<u16>) -> Option<Group> {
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
        ErrorKind::InvalidRequest if status == Some(NOT_FOUND) => Some(Group::Unsupported),
        ErrorKind::InvalidRequest => None,
    }
}

/// An invalid request with each status worth telling apart, and the group
/// it belongs to: written by hand, not taken from the code.
const INVALID_REQUESTS: [(Option<u16>, Option<Group>); 4] = [
    (None, None),
    (Some(400), None),
    (Some(404), Some(Group::Unsupported)),
    (Some(422), None),
];

/// Every error kind with the group it belongs to: one row for each kind
/// without a status, built from the list of all kinds, so the table cannot
/// be a row short, and one more for each status of an invalid request.
fn table() -> Vec<(ErrorKind, Option<u16>, Option<Group>)> {
    let without_status = kinds()
        .into_iter()
        .map(|kind| (kind, None, belongs_to(kind, None)));
    let invalid = INVALID_REQUESTS
        .into_iter()
        .filter(|(status, _)| status.is_some())
        .map(|(status, group)| (ErrorKind::InvalidRequest, status, group));
    without_status.chain(invalid).collect()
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

/// An error of `kind` with `status`, or with none.
fn error_with(kind: ErrorKind, status: Option<u16>) -> ProviderError {
    match status {
        Some(status) => error(kind).with_status(status),
        None => error(kind),
    }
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
    assert_eq!(table.len(), kinds().len() + 3);
    for (place, (kind, status, _)) in table.iter().enumerate() {
        let twice = table[..place]
            .iter()
            .any(|(earlier, with, _)| (earlier, with) == (kind, status));
        assert!(!twice, "{kind:?} with status {status:?} has two rows");
    }
    assert_eq!(
        kinds().len(),
        11,
        "the kinds this table was last read against"
    );
    let without_a_group: Vec<_> = table
        .iter()
        .filter(|(_, _, group)| group.is_none())
        .map(|(kind, status, _)| (*kind, *status))
        .collect();
    let invalid = ErrorKind::InvalidRequest;
    assert_eq!(
        without_a_group,
        [(invalid, None), (invalid, Some(400)), (invalid, Some(422))]
    );

    let places: Vec<_> = GROUPS.iter().map(|(group, _)| place(*group)).collect();
    assert_eq!(places, (0..GROUPS.len()).collect::<Vec<_>>());
    for (group, _) in GROUPS {
        let used = table.iter().any(|(_, _, of_kind)| *of_kind == Some(group));
        assert!(used, "no kind belongs to {group:?}");
    }
}

#[test]
fn every_kind_belongs_to_its_group() {
    for (kind, status, expected) in table() {
        assert_eq!(group(kind, status), expected, "{kind:?} {status:?}");
    }
    for (status, expected) in INVALID_REQUESTS {
        assert_eq!(group(ErrorKind::InvalidRequest, status), expected);
        assert_eq!(belongs_to(ErrorKind::InvalidRequest, status), expected);
    }
}

/// Only an invalid request is placed by its status: every other kind is in
/// the same group with any status, 404 included.
#[test]
fn a_status_places_no_kind_but_an_invalid_request() {
    for kind in kinds() {
        if kind == ErrorKind::InvalidRequest {
            continue;
        }
        for status in [400, 404, 422, 503] {
            assert_eq!(group(kind, Some(status)), group(kind, None), "{kind:?}");
        }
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

    for (kind, status, _) in table() {
        let stops = kind == ErrorKind::InvalidRequest && status != Some(404);
        let expected = if stops {
            Outcome::Stop
        } else {
            Outcome::MoveOn
        };
        assert_eq!(
            rule.after(&error_with(kind, status)),
            expected,
            "{kind:?} {status:?}"
        );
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

        for (kind, status, belongs_to) in table() {
            let expected = match belongs_to {
                Some(group) if group != off => Outcome::MoveOn,
                Some(_) | None => Outcome::Stop,
            };
            assert_eq!(
                rule.after(&error_with(kind, status)),
                expected,
                "{off:?} off, {kind:?} {status:?}"
            );
        }
    }
}

/// A 404 says that this target does not know the model or the path, which
/// another target may: it moves on with the `on_unsupported` switch, and
/// with no other. Any other invalid request stops whatever the switches.
#[test]
fn an_invalid_request_moves_on_only_with_status_404_and_on_unsupported() {
    let invalid = |status| error_with(ErrorKind::InvalidRequest, status);
    let on = FallbackRule::new(&all_on());
    let off = FallbackRule::new(&without(Group::Unsupported));
    let disabled = FallbackRule::new(&FallbackConfig {
        enabled: false,
        ..all_on()
    });

    assert_eq!(on.after(&invalid(Some(404))), Outcome::MoveOn);
    assert_eq!(off.after(&invalid(Some(404))), Outcome::Stop);
    assert_eq!(disabled.after(&invalid(Some(404))), Outcome::Stop);
    for status in [None, Some(400), Some(422)] {
        for rule in [on, off, disabled] {
            assert_eq!(rule.after(&invalid(status)), Outcome::Stop, "{status:?}");
        }
    }
    // Every switch but `on_unsupported` leaves a 404 moving on.
    for (group, _) in GROUPS {
        let rule = FallbackRule::new(&without(group));
        let expected = if group == Group::Unsupported {
            Outcome::Stop
        } else {
            Outcome::MoveOn
        };
        assert_eq!(rule.after(&invalid(Some(404))), expected, "{group:?} off");
    }
}

#[test]
fn the_switch_a_group_names_is_the_one_the_file_sets() {
    for (off, _) in GROUPS {
        let text = format!("[fallback]\n{} = false\n", off.field());
        let config = load(&open(&text), "config.toml").unwrap();
        let rule = FallbackRule::new(&config.fallback);

        assert_eq!(config.fallback, without(off), "{off:?}");
        for (kind, status, belongs_to) in table() {
            let stops = belongs_to.is_none_or(|group| group == off);
            let after = rule.after(&error_with(kind, status));
            assert_eq!(after == Outcome::Stop, stops, "{kind:?} {status:?}");
        }
    }
}

#[test]
fn a_disabled_rule_stops_after_every_error() {
    let rule = FallbackRule::new(&FallbackConfig {
        enabled: false,
        ..all_on()
    });

    for (kind, status, _) in table() {
        let after = rule.after(&error_with(kind, status));
        assert_eq!(after, Outcome::Stop, "{kind:?} {status:?}");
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

/// The wait a provider asked for never decides, and a status decides only
/// for an invalid request.
#[test]
fn the_wait_and_the_status_of_any_other_kind_do_not_decide() {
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
