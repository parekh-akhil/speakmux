//! A reload carries health over to the new chains for the keys that stay.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_health_common;
mod routing_kinds;

use routing_health_common::{AUTH, FIRST, config, cooling, error, fail, target, tracker};
use speakmux_core::config::{HealthConfig, load};
use speakmux_core::routing::health::{Cause, HealthTracker, State};
use speakmux_core::speech::ErrorKind;
use tokio::time::Instant;

#[test]
fn a_cooldown_and_a_count_move_with_their_key_and_the_rest_starts_fresh() {
    let now = Instant::now();
    let old = tracker();
    old.record_failure(&target("first", 1, "m"), &error(ErrorKind::Auth), now, now);
    fail(&old, &target("first", 2, "m"), 3, now);
    old.record_failure(&target("gone", 0, "m"), &error(ErrorKind::Auth), now, now);

    let new = tracker();
    // The key at place 1 is now at place 0; the one at place 2 stays; the
    // entry "gone" is gone.
    new.carry_from(&old, &|entry, place| match (entry, place) {
        ("first", 1) => Some(0),
        ("first", 2) => Some(2),
        _ => None,
    });

    assert_eq!(
        new.state(&target("first", 0, "m"), now),
        cooling(now + AUTH, Cause::Auth)
    );
    assert_eq!(
        new.state(&target("first", 2, "m"), now),
        cooling(now + FIRST, Cause::Failures)
    );
    assert_eq!(new.state(&target("first", 1, "m"), now), State::Available);
    assert_eq!(new.state(&target("gone", 0, "m"), now), State::Available);
    assert_eq!(new.tracked(), 2);
}

#[test]
fn a_disabled_tracker_takes_nothing() {
    let now = Instant::now();
    let old = tracker();
    old.record_failure(&target("first", 0, "m"), &error(ErrorKind::Auth), now, now);
    let off = HealthTracker::new(&HealthConfig {
        enabled: false,
        ..config()
    });
    off.carry_from(&old, &|_, place| Some(place));
    assert_eq!(off.tracked(), 0);
}

#[test]
fn a_key_keeps_its_place_only_while_its_entry_and_reference_stay() {
    let before = load(
        "[providers.a]\nkind = \"groq\"\ncredentials = [\"env:A\", \"env:B\"]\n\n[providers.b]\nkind = \"groq\"\ncredentials = [\"env:C\"]\n\n[providers.c]\nkind = \"openai_compatible\"\nbase_url = \"http://127.0.0.1:1/v1\"\ncredentials = [\"env:D\"]\n",
        "before.toml",
    )
    .unwrap();
    let after = load(
        "[providers.a]\nkind = \"groq\"\ncredentials = [\"env:B\", \"secret:A\"]\n\n[providers.b]\nkind = \"other\"\ncredentials = [\"env:C\"]\n\n[providers.c]\nkind = \"openai_compatible\"\nbase_url = \"http://127.0.0.1:2/v1\"\ncredentials = [\"env:D\"]\n",
        "after.toml",
    )
    .unwrap();
    assert_eq!(after.key_place(&before, "a", 1), Some(0));
    assert_eq!(after.key_place(&before, "a", 0), None);
    assert_eq!(after.key_place(&before, "b", 0), None);
    assert_eq!(after.key_place(&before, "c", 0), None);
    assert_eq!(after.key_place(&before, "nope", 0), None);
    assert_eq!(before.key_place(&before, "c", 0), Some(0));
}
