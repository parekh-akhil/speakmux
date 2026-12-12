//! The retry policy: which errors are retried, how many calls a target
//! gets, and the wait a provider asked for. No test waits; the random part
//! of a wait is a fixed fraction.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod routing_kinds;
mod routing_retry_common;

use std::time::Duration;

use routing_kinds::kinds;
use routing_retry_common::{Counting, FULL, PLENTY, config, error, millis, policy, timeout};
use speakmux_core::config::RetryConfig;
use speakmux_core::routing::retry::RetryPolicy;
use speakmux_core::speech::{ErrorKind, ProviderError};

#[test]
fn a_disabled_policy_never_retries_and_never_asks_the_jitter() {
    let off = RetryPolicy::new(&RetryConfig {
        enabled: false,
        ..config(10)
    });
    let jitter = Counting::new();
    let asked_to_wait = error(ErrorKind::Quota).with_retry_after(Duration::from_millis(1));

    for failure in [timeout(), error(ErrorKind::Transport), asked_to_wait] {
        for attempts_made in [0, 1, 2, 9] {
            assert_eq!(
                off.next_wait(attempts_made, &failure, PLENTY, &jitter),
                None
            );
        }
    }
    assert_eq!(jitter.asked(), 0);
}

#[test]
fn the_default_policy_waits_up_to_the_configured_base_delay() {
    let defaults = RetryConfig::default();
    let policy = RetryPolicy::new(&defaults);

    assert_eq!(
        policy.next_wait(1, &timeout(), PLENTY, &FULL),
        Some(defaults.base_delay())
    );
}

#[test]
fn no_retry_once_the_target_had_its_attempts() {
    let policy = policy(3);

    assert_eq!(policy.next_wait(1, &timeout(), PLENTY, &FULL), millis(100));
    assert_eq!(policy.next_wait(2, &timeout(), PLENTY, &FULL), millis(200));
    assert_eq!(policy.next_wait(3, &timeout(), PLENTY, &FULL), None);
    assert_eq!(policy.next_wait(4, &timeout(), PLENTY, &FULL), None);
    assert_eq!(policy.next_wait(u32::MAX, &timeout(), PLENTY, &FULL), None);

    let once = self::policy(1);
    assert_eq!(once.next_wait(1, &timeout(), PLENTY, &FULL), None);
}

#[test]
fn an_error_that_is_not_retryable_is_not_retried() {
    let policy = policy(10);
    let asked_to_wait = error(ErrorKind::Auth).with_retry_after(Duration::from_millis(1));
    let not_retryable = [
        error(ErrorKind::Auth),
        error(ErrorKind::UnsupportedCapability),
        error(ErrorKind::UnsupportedLanguage),
        error(ErrorKind::UnsupportedFormat),
        error(ErrorKind::InputTooLarge),
        error(ErrorKind::InvalidRequest),
        error(ErrorKind::InvalidResponse),
        error(ErrorKind::Upstream),
        error(ErrorKind::Upstream).with_status(400),
        error(ErrorKind::Upstream).with_status(499),
        asked_to_wait,
    ];
    for failure in not_retryable {
        assert!(!failure.is_retryable());
        assert_eq!(policy.next_wait(1, &failure, PLENTY, &FULL), None);
    }
}

#[test]
fn a_retryable_error_is_retried_after_the_computed_wait() {
    let policy = policy(10);
    let retryable = [
        timeout(),
        error(ErrorKind::Transport),
        error(ErrorKind::Upstream).with_status(500),
        error(ErrorKind::Upstream).with_status(503),
    ];
    for failure in retryable {
        assert_eq!(policy.next_wait(1, &failure, PLENTY, &FULL), millis(100));
    }
}

/// When a kind is retried, with every switch on and attempts left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Retried {
    /// After the computed wait, or the one the provider asked for.
    Always,
    /// Only after a wait the provider asked for.
    WhenTheProviderGaveAWait,
    /// Only when the status is 500 or above.
    WhenTheStatusIsAServerError,
    /// Never.
    Never,
}

/// The rule for each kind. The match has no arm for "any other kind", so a
/// kind that is added does not compile here until it has a rule.
fn retried(kind: ErrorKind) -> Retried {
    match kind {
        ErrorKind::Timeout | ErrorKind::Transport => Retried::Always,
        ErrorKind::Quota => Retried::WhenTheProviderGaveAWait,
        ErrorKind::Upstream => Retried::WhenTheStatusIsAServerError,
        ErrorKind::Auth
        | ErrorKind::UnsupportedCapability
        | ErrorKind::UnsupportedLanguage
        | ErrorKind::UnsupportedFormat
        | ErrorKind::InputTooLarge
        | ErrorKind::InvalidRequest
        | ErrorKind::InvalidResponse => Retried::Never,
    }
}

#[test]
fn every_kind_of_error_has_its_retry_rule() {
    let policy = policy(10);
    let computed = millis(100);
    let asked = Duration::from_millis(300);
    assert_eq!(
        kinds().len(),
        11,
        "the kinds this table was last read against"
    );

    for kind in kinds() {
        let rule = retried(kind);
        let plain = error(kind);
        let client_error = error(kind).with_status(400);
        let server_error = error(kind).with_status(503);
        let told_to_wait = error(kind).with_retry_after(asked);
        let server_error_told_to_wait = error(kind).with_status(503).with_retry_after(asked);

        let wait = |failure: &ProviderError| policy.next_wait(1, failure, PLENTY, &FULL);
        let when = |holds: bool, wait: Option<Duration>| wait.filter(|_| holds);

        assert_eq!(
            wait(&plain),
            when(rule == Retried::Always, computed),
            "{kind:?}"
        );
        assert_eq!(
            wait(&client_error),
            when(rule == Retried::Always, computed),
            "{kind:?} with status 400"
        );
        assert_eq!(
            wait(&server_error),
            when(
                matches!(rule, Retried::Always | Retried::WhenTheStatusIsAServerError),
                computed
            ),
            "{kind:?} with status 503"
        );
        assert_eq!(
            wait(&told_to_wait),
            when(
                matches!(rule, Retried::Always | Retried::WhenTheProviderGaveAWait),
                Some(asked)
            ),
            "{kind:?} with a wait from the provider"
        );
        assert_eq!(
            wait(&server_error_told_to_wait),
            when(rule != Retried::Never, Some(asked)),
            "{kind:?} with status 503 and a wait from the provider"
        );
    }
}

#[test]
fn a_quota_error_without_a_wait_from_the_provider_is_not_retried() {
    let policy = policy(10);
    let jitter = Counting::new();

    let quota = error(ErrorKind::Quota);
    assert!(quota.is_retryable());
    assert_eq!(policy.next_wait(1, &quota, PLENTY, &jitter), None);

    let payment_required = error(ErrorKind::Quota).with_status(402);
    assert_eq!(
        policy.next_wait(1, &payment_required, PLENTY, &jitter),
        None
    );
    assert_eq!(jitter.asked(), 0);
}

#[test]
fn the_wait_the_provider_asked_for_replaces_the_computed_one() {
    let policy = policy(10);
    let jitter = Counting::new();
    let asked = Duration::from_millis(730);

    let quota = error(ErrorKind::Quota).with_retry_after(asked);
    assert_eq!(policy.next_wait(1, &quota, PLENTY, &jitter), Some(asked));

    let unavailable = error(ErrorKind::Upstream)
        .with_status(503)
        .with_retry_after(asked);
    assert_eq!(
        policy.next_wait(4, &unavailable, PLENTY, &jitter),
        Some(asked)
    );
    assert_eq!(jitter.asked(), 0, "a given wait has no random part");
}

#[test]
fn a_wait_from_the_provider_above_the_longest_delay_is_not_waited_for() {
    let policy = RetryPolicy::new(&RetryConfig {
        max_delay_ms: 5_000,
        ..config(10)
    });
    let jitter = Counting::new();
    let asked = |kind, status: u16, seconds| {
        error(kind)
            .with_status(status)
            .with_retry_after(Duration::from_secs(seconds))
    };

    for (kind, status) in [(ErrorKind::Upstream, 503), (ErrorKind::Quota, 429)] {
        assert_eq!(
            policy.next_wait(1, &asked(kind, status, 3), PLENTY, &jitter),
            Some(Duration::from_secs(3)),
            "{kind:?}"
        );
        assert_eq!(
            policy.next_wait(1, &asked(kind, status, 5), PLENTY, &jitter),
            Some(Duration::from_secs(5)),
            "{kind:?}: a wait of exactly the longest delay is used"
        );
        assert_eq!(
            policy.next_wait(1, &asked(kind, status, 7), PLENTY, &jitter),
            None,
            "{kind:?}"
        );
    }
    let just_over = error(ErrorKind::Timeout).with_retry_after(Duration::from_nanos(5_000_000_001));
    assert_eq!(policy.next_wait(1, &just_over, PLENTY, &jitter), None);
    let forever = error(ErrorKind::Timeout).with_retry_after(Duration::MAX);
    assert_eq!(policy.next_wait(1, &forever, Duration::MAX, &jitter), None);
    assert_eq!(
        jitter.asked(),
        0,
        "a wait that is too long is not replaced by a computed one"
    );
}

#[test]
fn a_wait_from_the_provider_may_be_zero_and_must_end_before_the_time_left_does() {
    let policy = policy(10);
    let left = Duration::from_millis(500);
    let tick = Duration::from_nanos(1);
    let quota = |wait| error(ErrorKind::Quota).with_retry_after(wait);

    assert_eq!(
        policy.next_wait(1, &quota(Duration::ZERO), left, &FULL),
        Some(Duration::ZERO)
    );
    assert_eq!(
        policy.next_wait(1, &quota(Duration::ZERO), tick, &FULL),
        Some(Duration::ZERO)
    );
    // No time left: a retry at once would still start at the deadline.
    assert_eq!(
        policy.next_wait(1, &quota(Duration::ZERO), Duration::ZERO, &FULL),
        None
    );

    assert_eq!(
        policy.next_wait(1, &quota(left - tick), left, &FULL),
        Some(left - tick)
    );
    assert_eq!(policy.next_wait(1, &quota(left), left, &FULL), None);
    assert_eq!(policy.next_wait(1, &quota(left + tick), left, &FULL), None);
}

#[test]
fn without_honor_retry_after_the_wait_is_computed_and_quota_is_not_retried() {
    let policy = RetryPolicy::new(&RetryConfig {
        honor_retry_after: false,
        ..config(10)
    });
    let asked = Duration::from_secs(30);

    let unavailable = error(ErrorKind::Upstream)
        .with_status(503)
        .with_retry_after(asked);
    assert_eq!(
        policy.next_wait(2, &unavailable, PLENTY, &FULL),
        millis(200)
    );
    // The provider's wait is ignored, so it cannot rule a retry out either.
    assert_eq!(
        policy.next_wait(2, &unavailable, Duration::from_secs(1), &FULL),
        millis(200)
    );

    let jitter = Counting::new();
    let quota = error(ErrorKind::Quota).with_retry_after(asked);
    assert_eq!(policy.next_wait(1, &quota, PLENTY, &jitter), None);
    assert_eq!(
        policy.next_wait(1, &error(ErrorKind::Quota), PLENTY, &jitter),
        None
    );
    assert_eq!(jitter.asked(), 0);
}

#[test]
fn a_policy_copies_what_it_needs_from_the_configuration() {
    let policy = {
        let config = config(2);
        RetryPolicy::new(&config)
    };
    let copy = policy;

    assert_eq!(policy.next_wait(1, &timeout(), PLENTY, &FULL), millis(100));
    assert_eq!(copy, policy);
}
