//! The routing sections: `[retry]`, `[fallback]`, `[health]` and `[latency]`.
//!
//! Each section exists twice. The full type (such as [`RetryConfig`]) has a
//! value for every field and is what the routing code reads. The override
//! type (such as [`RetryOverride`]) is what one table of the file wrote: only
//! some fields, the others `None`. `with` lays an override over a full value,
//! field by field, so a table that sets one field changes one field.
//!
//! The defaults are in the `Default` implementation of each full type and
//! nowhere else. Times are whole milliseconds in fields ending in `_ms`, as in
//! the file; the method without the ending gives the same time as a
//! [`Duration`].

use std::time::Duration;

/// Declares a routing section: the full type with its defaults, the override
/// type with every field optional, `with`, which merges the two, and the
/// lists of fields that a report on a configuration prints.
macro_rules! section {
    (
        $(#[$config_doc:meta])*
        $config:ident,
        $(#[$over_doc:meta])*
        $over:ident {
            $(
                $(#[$field_doc:meta])*
                $field:ident: $ty:ty = $default:expr,
            )+
        }
    ) => {
        $(#[$config_doc])*
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct $config {
            $(
                $(#[$field_doc])*
                pub $field: $ty,
            )+
        }

        impl Default for $config {
            fn default() -> Self {
                Self { $( $field: $default, )+ }
            }
        }

        impl $config {
            /// This value with every field that `over` sets replaced.
            #[must_use]
            pub fn with(&self, over: &$over) -> Self {
                Self { $( $field: over.$field.unwrap_or(self.$field), )+ }
            }

            /// Every field in the order of the declaration: its name as the
            /// file writes it, and its value as the file would write it. A
            /// fraction keeps its point: 1.0 reads `1.0`, not `1`.
            #[must_use]
            pub fn fields(&self) -> Vec<(&'static str, String)> {
                // The `Debug` form of a switch, a whole number and a
                // fraction is the form a TOML file writes.
                vec![ $( (stringify!($field), format!("{:?}", self.$field)), )+ ]
            }
        }

        $(#[$over_doc])*
        #[derive(Debug, Clone, Copy, Default, PartialEq)]
        pub struct $over {
            $(
                #[doc = concat!(
                    "Replaces [`", stringify!($config), "::", stringify!($field),
                    "`] when set."
                )]
                pub $field: Option<$ty>,
            )+
        }

        impl $over {
            /// The names of the fields the table sets, as the file writes
            /// them, in the order of the declaration.
            #[must_use]
            pub fn set(&self) -> Vec<&'static str> {
                [ $( self.$field.map(|_| stringify!($field)), )+ ]
                    .into_iter()
                    .flatten()
                    .collect()
            }
        }
    };
}

section! {
    /// `[retry]`: calling the same target again after a failure that may not
    /// happen twice.
    RetryConfig,
    /// The fields of `[retry]` that one table of the file sets.
    RetryOverride {
        /// Whether a failed target is called again for the same request.
        /// Default `true`.
        enabled: bool = true,
        /// The most calls one target gets each time a request reaches it in
        /// a step, from 1 to 1000. Default 2, which is one retry. The count
        /// is per target and per step: a target written in two steps gets
        /// up to this many calls in each.
        max_attempts: u32 = 2,
        /// The longest wait before the first retry, in milliseconds, from 1
        /// to 86400000 (24 hours) and not above `max_delay_ms`. It doubles
        /// for each further retry. Default 250.
        base_delay_ms: u64 = 250,
        /// The longest wait before any retry, in milliseconds, from 1 to
        /// 86400000 (24 hours). Default 5000.
        max_delay_ms: u64 = 5_000,
        /// Whether a wait the provider asked for replaces the computed one.
        /// Default `true`.
        honor_retry_after: bool = true,
    }
}

impl RetryConfig {
    /// [`base_delay_ms`](Self::base_delay_ms) as a [`Duration`].
    #[must_use]
    pub fn base_delay(&self) -> Duration {
        Duration::from_millis(self.base_delay_ms)
    }

    /// [`max_delay_ms`](Self::max_delay_ms) as a [`Duration`].
    #[must_use]
    pub fn max_delay(&self) -> Duration {
        Duration::from_millis(self.max_delay_ms)
    }
}

section! {
    /// `[fallback]`: moving on to the next target after a failure, with one
    /// switch per group of errors.
    FallbackConfig,
    /// The fields of `[fallback]` that one table of the file sets.
    FallbackOverride {
        /// Whether a chain moves on after a failure at all. Default `true`.
        enabled: bool = true,
        /// Move on after a rejected key. Default `true`.
        on_auth: bool = true,
        /// Move on after a quota or rate limit error. Default `true`.
        on_quota: bool = true,
        /// Move on after the provider found the input too large. Default
        /// `true`.
        on_too_large: bool = true,
        /// Move on after the provider lacked a capability, a language or a
        /// format. Default `true`.
        on_unsupported: bool = true,
        /// Move on after a timeout, a transport error, an error status or an
        /// answer that could not be read. Default `true`.
        on_provider_error: bool = true,
    }
}

section! {
    /// `[health]`: remembering recent failures of a target and skipping it
    /// while it cools down.
    HealthConfig,
    /// The fields of `[health]` that one table of the file sets.
    HealthOverride {
        /// Whether a target that is cooling down is skipped. Default `true`.
        enabled: bool = true,
        /// The cooldown after a quota error for which the provider gave no
        /// time, in milliseconds, from 1 to 86400000 (24 hours). Default
        /// 60000.
        quota_cooldown_ms: u64 = 60_000,
        /// The cooldown after a rejected key, in milliseconds, from 1 to
        /// 86400000 (24 hours). Default 600000.
        auth_cooldown_ms: u64 = 600_000,
        /// How many failed attempts in a row start a cooldown, from 1 to
        /// 1000. Default 3.
        failure_threshold: u32 = 3,
        /// The first cooldown after that many failures, in milliseconds, from
        /// 1 to 86400000 (24 hours) and not above `max_cooldown_ms`. It
        /// doubles on each repeat. Default 30000.
        failure_cooldown_ms: u64 = 30_000,
        /// The longest cooldown the doubling reaches, in milliseconds, from 1
        /// to 86400000 (24 hours). It also bounds a wait the provider asked
        /// for with a quota error (`retry_after`). It does not bound
        /// `quota_cooldown_ms` and `auth_cooldown_ms`, which are used as
        /// written. Default 300000.
        max_cooldown_ms: u64 = 300_000,
    }
}

impl HealthConfig {
    /// [`quota_cooldown_ms`](Self::quota_cooldown_ms) as a [`Duration`].
    #[must_use]
    pub fn quota_cooldown(&self) -> Duration {
        Duration::from_millis(self.quota_cooldown_ms)
    }

    /// [`auth_cooldown_ms`](Self::auth_cooldown_ms) as a [`Duration`].
    #[must_use]
    pub fn auth_cooldown(&self) -> Duration {
        Duration::from_millis(self.auth_cooldown_ms)
    }

    /// [`failure_cooldown_ms`](Self::failure_cooldown_ms) as a [`Duration`].
    #[must_use]
    pub fn failure_cooldown(&self) -> Duration {
        Duration::from_millis(self.failure_cooldown_ms)
    }

    /// [`max_cooldown_ms`](Self::max_cooldown_ms) as a [`Duration`].
    #[must_use]
    pub fn max_cooldown(&self) -> Duration {
        Duration::from_millis(self.max_cooldown_ms)
    }
}

section! {
    /// `[latency]`: the numbers of the `latency` strategy. It has no switch of
    /// its own; it is used only where a `strategy` is `latency`.
    LatencyConfig,
    /// The fields of `[latency]` that one table of the file sets.
    LatencyOverride {
        /// The weight of the newest call in the moving average, above 0 and
        /// at most 1. Default 0.2.
        weight: f64 = 0.2,
        /// One request in this many tries first a target other than the
        /// fastest, each of the others in its turn, so that a target that
        /// became faster is noticed; from 2 to 1000. With 1 the fastest
        /// target would never be first, so 1 is refused. Default 10.
        explore_one_in: u32 = 10,
    }
}
