//! The routing sections of one table: what it sets, checked field by field
//! and then against the values the table inherits.

use super::error::Findings;
use super::raw::{RawFallback, RawHealth, RawLatency, RawRetry};
use super::values::{Bound, MIN_EXPLORE_ONE_IN, count, count_from, millis, ordered, weight};
use super::{
    FallbackOverride, HealthConfig, HealthOverride, LatencyOverride, RetryConfig, RetryOverride,
};

/// What a `[retry]` table sets. `base` is what it is laid over: the defaults
/// for the gateway's table, the gateway's value for a chain's.
pub(super) fn retry(raw: &RawRetry, base: &RetryConfig, out: &mut Findings) -> RetryOverride {
    let over = RetryOverride {
        enabled: raw.enabled,
        max_attempts: count(raw.max_attempts.as_ref(), "max_attempts", out),
        base_delay_ms: millis(raw.base_delay_ms.as_ref(), "base_delay_ms", out),
        max_delay_ms: millis(raw.max_delay_ms.as_ref(), "max_delay_ms", out),
        honor_retry_after: raw.honor_retry_after,
    };
    let effective = base.with(&over);
    ordered(
        &Bound {
            raw: raw.base_delay_ms.as_ref(),
            name: "base_delay_ms",
            value: effective.base_delay_ms,
        },
        &Bound {
            raw: raw.max_delay_ms.as_ref(),
            name: "max_delay_ms",
            value: effective.max_delay_ms,
        },
        out,
    );
    over
}

/// What a `[fallback]` table sets. Every field is a switch, so nothing can be
/// out of range.
pub(super) fn fallback(raw: &RawFallback) -> FallbackOverride {
    FallbackOverride {
        enabled: raw.enabled,
        on_auth: raw.on_auth,
        on_quota: raw.on_quota,
        on_too_large: raw.on_too_large,
        on_unsupported: raw.on_unsupported,
        on_provider_error: raw.on_provider_error,
    }
}

/// What a `[health]` table sets. `base` is as for [`retry`].
pub(super) fn health(raw: &RawHealth, base: &HealthConfig, out: &mut Findings) -> HealthOverride {
    let over = HealthOverride {
        enabled: raw.enabled,
        quota_cooldown_ms: millis(raw.quota_cooldown_ms.as_ref(), "quota_cooldown_ms", out),
        auth_cooldown_ms: millis(raw.auth_cooldown_ms.as_ref(), "auth_cooldown_ms", out),
        failure_threshold: count(raw.failure_threshold.as_ref(), "failure_threshold", out),
        failure_cooldown_ms: millis(raw.failure_cooldown_ms.as_ref(), "failure_cooldown_ms", out),
        max_cooldown_ms: millis(raw.max_cooldown_ms.as_ref(), "max_cooldown_ms", out),
    };
    let effective = base.with(&over);
    ordered(
        &Bound {
            raw: raw.failure_cooldown_ms.as_ref(),
            name: "failure_cooldown_ms",
            value: effective.failure_cooldown_ms,
        },
        &Bound {
            raw: raw.max_cooldown_ms.as_ref(),
            name: "max_cooldown_ms",
            value: effective.max_cooldown_ms,
        },
        out,
    );
    over
}

/// What a `[latency]` table sets.
pub(super) fn latency(raw: &RawLatency, out: &mut Findings) -> LatencyOverride {
    let explore_one_in = raw.explore_one_in.as_ref();
    LatencyOverride {
        weight: weight(raw.weight.as_ref(), "weight", out),
        explore_one_in: count_from(MIN_EXPLORE_ONE_IN, explore_one_in, "explore_one_in", out),
    }
}
