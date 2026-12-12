# 0005. Routing: retries, fallback, selection and health

## Status

Proposed, 2026-12-12.

## Context

The design says a chain is an ordered list of steps and that "on timeout or a
retryable error the next step runs". That is not enough to build from:

- It does not say when the same provider is tried again and how long to wait.
- It does not say which errors move a chain on. A rejected key or a clip that is
  too large is not worth sending again, yet another provider may well succeed.
- People hold several keys for one provider, and several providers that can do
  the same job. They want requests spread over them, or sent to the fastest.
- A key that has just hit its quota is tried again on every request, which
  wastes time on each one.

The provider interface already gives each failure a kind (`ErrorKind`) and a
retry rule (`ProviderError::is_retryable`), and a `retry_after` value when the
provider sent one.

## Decision

### 1. Words

- A **target** is one provider entry, one model and one credential.
- A **step** of a chain holds one or more targets that can do the same job, and
  a strategy for choosing among them.
- A **chain** is an ordered list of steps.
- An **attempt** is one call to one target.

A provider entry with several credentials produces one target per credential.

### 2. What happens after a failed attempt

Each error kind has one of four outcomes.

| Error kind | Outcome |
| --- | --- |
| `Timeout`, `Transport`, `Upstream` with status 500 or above | Retry the same target, then move on |
| `Quota` | Retry the same target only if the provider gave a `retry_after` that fits in the time left; otherwise move on |
| `Auth`, `InputTooLarge`, `UnsupportedCapability`, `UnsupportedLanguage`, `UnsupportedFormat`, `InvalidResponse`, `Upstream` below 500 | Move on, no retry |
| `InvalidRequest` | Stop the chain and return the error |

"Move on" means the next target of the same step, and after the last target the
next step. `InvalidRequest` stops the chain because the request itself is wrong
and every provider would refuse it.

A status of 402 (payment required) maps to `Quota` without a `retry_after`, so it
is never retried on the same target.

`is_retryable` keeps its meaning, "sending the same request again may succeed".
The table above is a second rule, owned by the chain engine.

### 3. Retry with exponential backoff

- A target gets at most `max_attempts` calls for one request (default 2, so one
  retry).
- The wait before retry *n* is a random time between zero and
  `base_delay × 2^(n-1)`, capped at `max_delay` (defaults 250 ms and 5 s). The
  random part stops many clients retrying at the same moment.
- When the provider sent `retry_after`, that value is used in place of the
  computed wait.
- A retry never starts if the wait would pass the step deadline or the overall
  deadline. The chain moves on instead.
- Text to speech that was split into chunks retries one chunk, not the whole
  text.

### 4. Choosing among the targets of a step

A step has a `strategy`:

| Strategy | Order in which targets are tried |
| --- | --- |
| `ordered` (default) | As written in the configuration |
| `round_robin` | Starting one place further on each request, so requests are spread evenly |
| `latency` | Fastest first, by a moving average of each target's recent successful calls |

For `latency`:

- The average is exponential, with weight 0.2 for the newest call, kept apart for
  speech to text and text to speech.
- A target with no measurement yet is tried before measured ones, so every
  target gets measured.
- One request in ten uses `round_robin` order, so a target that became faster is
  noticed.
- Latency is the time of the whole call. It is not corrected for the length of
  the clip or the text. Over many requests the lengths even out; the first few
  measurements can mislead.

Whatever the strategy, a failed attempt moves on to the next target in that
order. The strategy sets the order; it does not limit how many are tried.

### 5. Health and cooldowns ("smart fallback")

The gateway remembers recent failures per target and skips a target that is
cooling down, without calling it.

| Cause | Cooldown |
| --- | --- |
| `Quota` | `retry_after` when given, otherwise 60 s |
| `Auth` | 10 minutes, and the dashboard and the log show the key as rejected |
| Three failed attempts in a row of kind `Timeout`, `Transport` or `Upstream` 500 or above | 30 s, doubling on each repeat up to 5 minutes |

- A success clears the failure count and the doubling.
- When a cooldown ends, the next request tries the target once. If it fails, the
  cooldown starts again.
- A skipped target is not an attempt and uses no time.
- If every target of every step is cooling down, the chain does not fail at
  once. It tries the target whose cooldown ends soonest, except one cooling down
  for `Auth`. If only rejected keys are left, the answer is `chain_exhausted`.
- Health is kept in memory. It starts empty when the gateway starts.

### 6. Limits that always hold

- Each step has a deadline and the chain has an overall deadline. No retry,
  wait or fallback passes them.
- A request is never sent to two targets at the same time.
- The response says what happened: `X-Speakmux-Attempts` counts calls made, and
  `X-Speakmux-Provider` and `X-Speakmux-Model` name the target that answered.
- When a chain runs out, the error is `chain_exhausted` and its message lists
  each attempt's target and error code, without any credential.

### 7. Configuration shape

```toml
[providers.groq]
credentials = ["env:GROQ_KEY_1", "env:GROQ_KEY_2"]
strategy = "round_robin"            # among this provider's credentials

[chains.default-stt]
deadline_ms = 20000

[[chains.default-stt.steps]]
targets = ["groq/whisper-large-v3-turbo", "deepgram/nova-3"]
strategy = "latency"                # among the targets of this step
deadline_ms = 8000

[[chains.default-stt.steps]]
targets = ["local/whisper-small"]

[retry]
enabled = true
max_attempts = 2
base_delay_ms = 250
max_delay_ms = 5000

[health]
enabled = true

[chains.default-stt.fallback]       # override for one chain
on_auth = false
```

A target written as `provider/model` stands for one target per credential of
that provider, ordered by the provider's own `strategy`. The exact field names
are settled with the configuration schema in the plan.

### 8. Every behaviour has its own switch

Each behaviour above is a separate part of the engine with its own section in
the configuration and its own `enabled` switch. A user turns on what they need,
and a part that is off costs nothing and cannot affect a request.

| Section | Switches | Default | When it is off |
| --- | --- | --- | --- |
| `[retry]` | `enabled`, `max_attempts`, `base_delay_ms`, `max_delay_ms`, `honor_retry_after` | on | A failed target is never called again for the same request |
| `[fallback]` | `enabled`, and one switch per error group: `on_auth`, `on_quota`, `on_too_large`, `on_unsupported`, `on_provider_error` | on, every group on | The first failure is returned to the caller; with one group off, that kind of error stops the chain |
| `[health]` | `enabled`, `quota_cooldown_ms`, `auth_cooldown_ms`, `failure_threshold`, `failure_cooldown_ms`, `max_cooldown_ms` | on | No target is ever skipped; every request tries targets in strategy order |
| `strategy` on a step or provider | `ordered`, `round_robin`, `latency` | `ordered` | `ordered` is the plain behaviour: no spreading, no measuring |
| `[latency]` | `weight`, `explore_one_in` | used only by the `latency` strategy | Not applicable |

Rules for these switches:

- Each section can be set once for the whole gateway and overridden on one
  chain. A chain's value wins.
- Every number in this record is a default in that table's sections. None is
  fixed in code.
- With `[retry]`, `[fallback]` and `[health]` all off and every strategy
  `ordered`, a chain calls its first target once and returns what it gets.
- An unknown switch or a value out of range is an error when the configuration
  is loaded, with the file, line and allowed values. It is never ignored.
- `speakmux check-config` prints the effective value of every switch for every
  chain, so a user can see what will run.

In the code, each part is its own module behind a small interface (a retry
policy, a fallback rule, a health tracker, a selector). The engine composes
them, and each is tested alone. A new strategy or a new rule is a new module and
one line where they are registered, with no change to the others.

Compile-time features (Cargo features) are kept for parts that bring heavy
dependencies, so that a build can leave them out: `local-speech` for the local
engines, and later the embedded dashboard. Routing has no heavy dependency, so
its switches are in the configuration, where a user can change them without
building the gateway again.

## Consequences

- A request that one provider cannot serve (wrong format, clip too large,
  rejected key, a capability the provider lacks) reaches a provider that can,
  where one is configured.
- A bad key or an exhausted quota costs time on one request, not on every one.
- Health and latency live in memory in one process. Several gateway processes do
  not share them, and a restart forgets them. That is acceptable for a
  self-hosted, single-process gateway.
- Behaviour depends on timing and on random waits, so the engine takes its clock
  and its random source as inputs, and tests supply fixed ones.
- The numbers above are defaults, changed in the configuration (point 8). None
  is tuned against real traffic yet.
- More switches mean more combinations to test. The engine's tests cover each
  part alone, all parts off, and all parts on; not every combination.
- The design's sentence "on an auth or quota error the next credential is tried
  before the chain moves on" becomes a case of the table in point 2: the next
  credential is the next target.
- Sending one request to two providers at once and taking the first answer
  ("hedging") is left out. It doubles provider cost and can be added later as a
  strategy.
