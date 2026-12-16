# 0005. Routing: retries, fallback, selection and health

## Status

Accepted, 2026-12-12.

The record was accepted before the code was written. Building it showed gaps,
and some rules had to change. The text below states the rules as they are
built. The section "Changes since this record was first accepted" lists what
moved.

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
- A **key** is one provider entry and one of its credentials, whatever the
  model.
- A **written target** is a target as a step writes it, `provider/model`. It
  stands for one target per credential of that provider entry. The text is
  split at the first `/`, so a model may itself contain one:
  `groq/canopylabs/orpheus-v1-english` is the model
  `canopylabs/orpheus-v1-english` of the entry `groq`.
- A **step** of a chain holds one or more written targets that can do the same
  job, and a strategy for choosing among them.
- A **chain** is an ordered list of steps. It serves speech to text or text to
  speech, never both.
- An **attempt** is one call to one target.

A target prints as `provider/model` for the first credential of the entry, and
with `#` and the place of the credential for a later one: `groq/whisper#2` is
the second credential in the entry's list. A credential itself is never
printed.

### 2. What happens after a failed attempt

Each error kind has one of four outcomes.

| Error kind | Outcome |
| --- | --- |
| `Timeout`, `Transport`, `Upstream` with status 500 or above | Retry the same target, then move on |
| `Quota` | Retry the same target only if the provider gave a `retry_after` that is used (point 3); otherwise move on |
| `Auth`, `InputTooLarge`, `UnsupportedCapability`, `UnsupportedLanguage`, `UnsupportedFormat`, `InvalidResponse`, `Upstream` below 500 or without a status | Move on, no retry |
| `InvalidRequest` with status 404 | Move on, no retry |
| `InvalidRequest` with any other status or without one | Stop the chain and return the error |

"Move on" means the next credential of the same written target, then the next
written target of the step, and after the last one the next step.
`InvalidRequest` stops the chain because the request itself is wrong and every
provider would refuse it.

That reason does not hold for a status of 404. The engine sends each target
its own model, so a 404 says that this target does not know the model or the
path: a model that was retired or mistyped, or a `base_url` with the wrong
path. Another target may well answer. So an `InvalidRequest` with status 404
moves on, in the group of the `on_unsupported` switch (point 8): the target
lacks what was asked of it. The error keeps its kind and its code,
`invalid_request`. It is not retried, health does not count it, and it leaves
a latency average alone. The OpenAI-compatible adapter gives the kind
`InvalidRequest` to the statuses 400, 404 and 422.

A call that the engine cut because a deadline passed is a failure of kind
`Timeout` for this table.

The OpenAI-compatible adapter maps a status of 402 (payment required) to
`Quota`, like 429. Without a `retry_after` it is not retried on the same
target.

Three rules read an error, and each has one home:

- `ProviderError::is_retryable`: sending the same request again may succeed.
  The retry policy uses it.
- The table above, without its retries, is the fallback rule.
- `ProviderError::is_providers_fault`: the failure shows the provider to be
  slow, unreachable or broken. It is true for `Timeout`, `Transport`, and
  `Upstream` with status 500 or above or without a status. Health and the
  `latency` strategy use it (points 4 and 5).

### 3. Retry with exponential backoff

- A target gets at most `max_attempts` calls in one step for one request
  (default 2, so one retry). The count is per target and per step: a target
  written in two steps gets its calls in each.
- The wait before retry *n* is a random time between zero and
  `base_delay × 2^(n-1)`, capped at `max_delay` (defaults 250 ms and 5 s). The
  random part stops many clients retrying at the same moment.
- When the provider sent `retry_after` and `honor_retry_after` is on, that
  value is the wait, as given and with no random part. When it is longer than
  `max_delay`, it is not waited for and there is no retry: the chain moves on,
  so a caller is not held where another target could answer.
- With `honor_retry_after` off, the provider's value is ignored. Other errors
  use the computed wait, and a `Quota` error is not retried.
- A retry is made only if its wait ends before the step's time is over. A wait
  that would end at that moment, or after it, is not made. After a wait the
  clock is read again, and no call starts once the step's time is over.
- A retry calls the same target again even if the failure started a cooldown
  for it (point 5).
- Text longer than a target accepts is spoken in pieces
  ([decision record 0006](0006-http-server-and-public-api.md), point 6). Each
  piece is a call of its own with its own count of `max_attempts`, and a retry
  sends one piece again, not the whole text.

### 4. Choosing among the targets of a step

Two strategies order the targets of a step:

- the step's `strategy` orders its written targets;
- within a written target, the provider entry's `strategy` orders its
  credentials.

So after a failure the next credential of the same provider entry is tried
before the next written target. The credentials of a written target are
ordered when a request reaches it, not before. A round robin among the keys of
a provider therefore moves only for requests that reach that provider, and
`round_robin` at both levels spreads the first calls evenly over every pair of
written target and key.

| Strategy | Order |
| --- | --- |
| `ordered` (default) | As written in the configuration |
| `round_robin` | Starting one place further on each request that reaches the step, so requests are spread evenly |
| `latency` | Never called first; then fastest first by a moving average; then called and never answered |

For `latency`:

- The average is exponential: the first answer is taken as it is, and each
  later one has the weight `weight` (default 0.2). It is kept per chain and per
  step, so speech to text and text to speech are never mixed.
- A target that was never called is tried before measured ones, so every
  target gets measured.
- A target that was called and has never answered is tried after every
  measured one, until an answer gives it a first measurement. Otherwise a
  target that never works would be first on every request.
- A failure that is the provider's fault (point 2) counts as a call that took
  the whole time of its step (point 6), or the target's average when that is
  longer. A failure never lowers an average. It never starts one either.
- Any other failure leaves the average alone.
- A call that the engine cut counts as such a failure only when it had the
  whole time of its step.
- One request in `explore_one_in` (default 10), chosen at random, puts first a
  target other than the fastest. The others take that place in turn, in
  written order. The rest follow in latency order. With two targets the slower
  one is first on one request in `explore_one_in`. This is how a target that
  became faster is noticed. `explore_one_in` is at least 2: with 1 the fastest
  target would never be first.
- For a step, the time of a written target is the average over the calls of
  all its credentials.
- `strategy = "latency"` on a provider entry orders that entry's credentials
  by the same rules, each written target of each step on its own, with the
  `[latency]` values of the chain being served.
- For text spoken in pieces, the target's answer counts once, with the time of
  its pieces added up. A piece that fails counts like any failed call, and a
  cut counts with the time the target had when its first piece started.
- Latency is the time of the whole call. It is not corrected for the length of
  the clip or the text. Over many requests the lengths even out; the first few
  measurements can mislead.

Whatever the strategy, a failed attempt moves on to the next target in that
order. The strategy sets the order; it does not limit how many are tried.

### 5. Health and cooldowns ("smart fallback")

A chain remembers recent failures and skips a target that is cooling down,
without calling it.

| Cause | Cooldown | Belongs to |
| --- | --- | --- |
| `Quota` | `retry_after` when given, held to `max_cooldown_ms`; otherwise `quota_cooldown_ms` (60 s) | The key, for every model |
| `Auth` | `auth_cooldown_ms` (10 minutes) | The key, for every model |
| `failure_threshold` (3) failures in a row that are the provider's fault | `failure_cooldown_ms` (30 s), doubling on each repeat up to `max_cooldown_ms` (5 minutes) | The target |

What counts and what clears:

- A failure that is the provider's fault (point 2) counts toward the
  threshold. A call that the engine cut counts only when it had the whole time
  of its step (point 6). A timeout that the provider reported always counts.
- `Quota` and `Auth` start their cooldown at once. They neither count toward
  the threshold nor clear the count. No other failure counts or clears.
- Only a success breaks a row of failures.
- Two records say something of a target: the one of its key, which holds a
  `Quota` or `Auth` cooldown, and the one of the target itself, which holds
  the failure count, the doubling and the failure cooldown. What a call does
  to a record is decided by the cooldown of that record alone, never by the
  other's.
- A success clears a record, unless the record's cooldown is running and
  began when the call did or later. So a success ends each cooldown that began
  before its call did, and leaves one that began while the call was under
  way: the answer says nothing of the time since that one started. Clearing
  the target's record clears its failure count and the doubling too, and with
  no failure cooldown running any success clears them. A target that answers
  a call made after it was set aside is not kept aside.
- A counted failure changes nothing while the target's own failure cooldown
  runs. Nor does one whose call began before that cooldown did, or at the same
  moment, however late it fails: the cooldown has already answered for that
  time. A cooldown of the key leaves no failure out. A target that fails while
  only its key is set aside, or whose call was under way when its key was set
  aside, is counted. `Quota` and `Auth` always apply.
- Text spoken in pieces is one success, told when the last piece has answered
  and dated to the start of that last call. It so ends a cooldown that began
  while the target spoke the earlier pieces. A piece that fails counts at
  once. A cut counts as a cut of the whole text, with the time the target had
  when its first piece started.
- When a cooldown ends, the next request calls the target. If that call fails
  and counts, the cooldown starts again at once, twice as long, and so on up
  to `max_cooldown_ms`, until a success.
- `max_cooldown_ms` bounds the doubling and a provider's `retry_after`. It
  does not bound `quota_cooldown_ms` and `auth_cooldown_ms`, which are used as
  written.
- A cooldown of no length is none: a `retry_after` of zero sets nothing aside.
- When two cooldowns of one target overlap, the later end stays. A rejected
  key is always shown as `Auth`: no `Quota` error changes that cause or
  shortens the cooldown, and one that ends later lengthens it, still as
  `Auth`.
- The state of a target can be read (`Chain::state`): available, or cooling
  down until a time, with the cause. A dashboard and a log that show a
  rejected key are later work.

Skipping:

- A skipped target is not an attempt, uses no time and is not in the list of
  attempts.
- If every target of every step is skipped and no call was made, the chain
  does not fail at once. It calls one target after all: the one whose cooldown
  ends soonest, and never one cooling down for `Auth`. That call has the time
  of its step, the usual retries and the usual fallback rule. No second
  target is tried after it. If it answers, its cooldown ends.
- While every target is cooling down, each request therefore makes that one
  try.
- If only rejected keys are left, no call is made and the request ends with
  `provider_auth`, as the request whose calls found them rejected did. A
  target refused by its limits beside them changes that as little as it does
  beside a failed call.
- A target refused by its limits (decision record 0006, point 6) is an attempt
  and not a call. It does not stand in the way of the one try, when every
  other target is cooling down.

Limits:

- Health is kept per chain. Two chains that use the same key do not share
  what they learned: a key one chain has set aside is still tried by the
  other until it fails there too.
- Health is kept in memory. It starts empty when the gateway starts.

### 6. Limits that always hold

- The chain has a deadline, `deadline_ms`, which is required. A step may have
  its own, not above the chain's. A step without one has the chain's.
- The **whole time of a step** is what the step has when it starts: its
  deadline, or what is left of the chain's when that is less. The first call
  of a step has all of it. A later call has what the calls and waits before
  it left over.
- No call starts once the step's time or the chain's deadline is over, and a
  call under way is cut at that moment. No retry, wait or fallback passes
  them.
- A request is never sent to two targets at the same time.
- An answer says what happened: the target that answered and every attempt,
  each with its target, its outcome and its time. The response headers
  `X-Speakmux-Attempts`, `X-Speakmux-Provider` and `X-Speakmux-Model` are
  made from this by the HTTP server.
- A request without an answer ends with one of these errors:

  | Case | Code |
  | --- | --- |
  | A target failed and the fallback rule did not allow another | The code of that failure |
  | No call was made, because the key of every target that could be sent the request is set aside as rejected | `provider_auth` |
  | No call was made, and a target refused the request by its limits | The code of the first refusal |
  | The chain's deadline passed | `provider_timeout` |
  | Every call failed with the same code, other than `invalid_request` | That code |
  | The calls failed with different codes or all with `invalid_request` | `chain_exhausted` |
  | The request is not of the chain's kind | `chain_kind_mismatch` |

- The engine's `chain_exhausted` error lists each attempt's target and error
  code, without any credential, URL or text from a provider. The HTTP server
  answers with a fixed message and puts the attempts in a header.

### 7. Configuration shape

```toml
[providers.groq]
credentials = ["env:GROQ_KEY_1", "env:GROQ_KEY_2"]
strategy = "round_robin"            # among this provider's credentials

[providers.backup]
kind = "openai_compatible"          # the adapter; the entry's name when absent
base_url = "https://speech.example.com/v1"
credentials = ["env:BACKUP_KEY"]

[providers.local]
kind = "openai_compatible"
base_url = "http://127.0.0.1:8000/v1"
credentials = ["env:LOCAL_KEY"]

[chains.default-stt]
kind = "stt"                        # "stt" or "tts"
deadline_ms = 20000

[[chains.default-stt.steps]]
targets = ["groq/whisper-large-v3-turbo", "backup/whisper-1"]
strategy = "latency"                # among the targets of this step
deadline_ms = 8000

[[chains.default-stt.steps]]
targets = ["local/whisper-small"]   # no deadline of its own: the chain's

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

This file loads, and a test holds it to that.

Provider entries:

- A name is 1 to 64 characters: lowercase letters, digits, `-` and `_`. A
  chain name follows the same rule.
- `kind` names the adapter. It is the entry's name when absent. The registry
  knows `groq` and `openai_compatible` today. Both serve speech to text and
  text to speech.
- `base_url` is required for `openai_compatible` and refused for `groq`, whose
  address is fixed. It is an absolute `http` or `https` URL with a host, and
  without a user name, a password, a query or a fragment, so it cannot carry a
  secret.
- `credentials` holds at least one reference, each written `env:NAME`. The
  secret is the value of that environment variable. It is never written in the
  file, and a value that is not a reference is refused without being repeated.
- `strategy` orders the entry's credentials (point 4). Default `ordered`.

Chains and steps:

- `kind` (`stt` or `tts`) and `deadline_ms` are required. A chain has at least
  one step.
- A step has at least one target, an optional `strategy` (default `ordered`)
  and an optional `deadline_ms`, not above the chain's.
- A target names a configured provider entry. Its model is 1 to 200
  characters, without whitespace, control characters or invisible characters.
- A chain may only name a provider whose kind serves the chain's kind.

Loading a file checks its form. Whether a kind exists, whether it takes a
`base_url` and whether it serves a chain's kind is known to the provider
registry: `check-config` asks it, and so does the code that builds providers
and chains.

Values:

| Field | Allowed |
| --- | --- |
| Every field ending in `_ms` | 1 to 86400000 (24 hours) |
| `max_attempts`, `failure_threshold` | 1 to 1000 |
| `explore_one_in` | 2 to 1000 |
| `weight` | Above 0, at most 1 |
| `base_delay_ms` | Not above `max_delay_ms` |
| `failure_cooldown_ms` | Not above `max_cooldown_ms` |

The same credential twice in one entry, or the same target twice in one step,
is an error: it would get a double share of the requests. The same target in
two steps is allowed.

Known limit: a provider entry needs at least one credential, so a provider
without a key cannot be configured. The local engines have none. That rule
gets an exception in the local-engine milestone.

### 8. Every behaviour has its own switch

Each behaviour above is a separate part of the engine with its own section in
the configuration. A user turns on what they need, and a part that is off
costs nothing and cannot affect a request.

| Section | Switches | Default | When it is off |
| --- | --- | --- | --- |
| `[retry]` | `enabled`, `max_attempts`, `base_delay_ms`, `max_delay_ms`, `honor_retry_after` | on | A failed target is not called again in that step for the same request |
| `[fallback]` | `enabled`, and one switch per error group: `on_auth`, `on_quota`, `on_too_large`, `on_unsupported`, `on_provider_error` | on, every group on | No other target is tried: the failure is returned. With one group off, that kind of error stops the chain |
| `[health]` | `enabled`, `quota_cooldown_ms`, `auth_cooldown_ms`, `failure_threshold`, `failure_cooldown_ms`, `max_cooldown_ms` | on | No target is ever skipped and nothing is remembered; every request tries targets in strategy order |
| `strategy` on a step or provider | `ordered`, `round_robin`, `latency` | `ordered` | `ordered` is the plain behaviour: no spreading, no measuring |
| `[latency]` | `weight`, `explore_one_in` | used only by the `latency` strategy | Not applicable |

The error groups of `[fallback]`:

| Switch | Error kinds |
| --- | --- |
| `on_auth` | `Auth` |
| `on_quota` | `Quota` |
| `on_too_large` | `InputTooLarge` |
| `on_unsupported` | `UnsupportedCapability`, `UnsupportedLanguage`, `UnsupportedFormat`, `InvalidRequest` with status 404 |
| `on_provider_error` | `Timeout`, `Transport`, `InvalidResponse`, `Upstream` with any status |
| none | `InvalidRequest` with any other status or without one always stops the chain |

Rules for these switches:

- Each section can be set once for the whole gateway and overridden on one
  chain, field by field. A chain's value wins.
- Every number in this record is the default of a configuration field. None
  is fixed in routing code.
- Fallback is about other targets. With `[fallback]` off and `[retry]` on, the
  same target is still retried, and the last failure is returned.
- With `[retry]`, `[fallback]` and `[health]` all off and every strategy
  `ordered`, a chain calls its first target once and returns what it gets.
- An unknown key, a missing key, a value of the wrong type or out of range, or
  an entry written twice is an error when the configuration is loaded, with
  the file, line and column and what is allowed. It is never ignored.
- `speakmux check-config` checks a file and prints the effective value of
  every switch for every chain, so a user can see what will run. It also
  refuses a provider kind the registry does not know, a `base_url` that does
  not fit its kind, and a chain whose target cannot serve the chain's kind. It
  resolves and prints no secret: it says only whether each variable is set. A
  variable that is not set is reported and is not an error.

In the code, each part is its own module behind a small interface:
`routing::retry`, `routing::fallback`, `routing::health` and
`routing::select`. They do not use each other, and each is tested alone. The
engine composes them and adds the two deadlines. Beyond that it does two
things of its own. It turns a call that a deadline cut into a failure of kind
`Timeout` (point 2). And when every target is cooling down it makes the single
try of point 5, on the target whose cooldown ends soonest among those that
health names as worth trying. A new strategy is a new case of `Strategy` and
its order in `routing::select`, with no change to the other parts. A new
provider kind is one entry in the registry's table.

Compile-time features (Cargo features) are kept for parts that bring heavy
dependencies, so that a build can leave them out: `local-speech` for the local
engines, and later the embedded dashboard. Routing has no heavy dependency, so
its switches are in the configuration, where a user can change them without
building the gateway again.

## Consequences

- A request that one provider cannot serve (wrong format, clip too large,
  rejected key, a capability the provider lacks, a model it does not know)
  reaches a provider that can, where one is configured.
- A bad key or an exhausted quota costs time on one request, not on every one.
- Health and latency live in memory, per chain, in one process. Chains do not
  share them, several gateway processes do not share them, and a restart
  forgets them. That is acceptable for a self-hosted, single-process gateway.
  Sharing health between the chains of one process is later work.
- Behaviour depends on timing and on random waits. The engine reads the tokio
  clock and takes its random source as an input; health and selection are
  given the time. Tests pause the clock and supply a fixed random source.
- The numbers above are defaults, changed in the configuration (point 8). None
  is tuned against real traffic yet.
- More switches mean more combinations to test. The engine's tests cover each
  part off alone, all parts off, and all parts on; not every combination.
- A target that failed once and never answered waits behind the measured
  ones. It is called again when they fail or are skipped, or on an exploring
  request.
- `openai_compatible` is declared to serve both kinds of chain, because what a
  self-hosted server offers cannot be known without calling it. A side such a
  server lacks shows as an error of the call.
- The design's sentence "on an auth or quota error the next credential is tried
  before the chain moves on" becomes a case of the table in point 2: the next
  credential is the next target.
- Sending one request to two providers at once and taking the first answer
  ("hedging") is left out. It doubles provider cost and can be added later as a
  strategy.
- The engine is reached through the HTTP server. The status of each code,
  `chain_kind_mismatch` included, is in decision record 0006.

## Changes since this record was first accepted

- Chain `kind` and `deadline_ms` are required, and a step without a deadline
  has the chain's. The first text gave no kind, no default and no rule.
- The example is a complete file that loads. The first one named providers it
  did not configure.
- Every value has a range with an upper bound, and an entry written twice is
  an error. The first text gave no bounds.
- `explore_one_in` starts at 2. The first text gave no lowest value, and 1
  would keep the fastest target from ever being first.
- A retry needs its wait to end before the deadline, not at it. A retry with
  no time to run is no retry.
- A provider's `retry_after` above `max_delay` is not waited for. The first
  text used it without a bound, which could hold a request where another
  target could answer.
- `max_attempts` is counted per target per step. The first text said "for one
  request".
- "`[fallback]` off: the first failure is returned" became "no other target is
  tried": with retry on, the same target is retried first.
- `Quota` and `Auth` cooldowns belong to the key, for every model. The first
  text kept everything per target, so a rejected key was tried again with
  each model.
- A success ends a running cooldown, and does not only clear the count. A
  target that answers should not stay aside.
- Results of calls that began before a cooldown are left out. Without that,
  calls under way doubled a cooldown or ended one.
- The record of a key and the record of a target are each judged by their own
  cooldown. Judged as one, a success ended a cooldown of the key that began
  while its call was under way, and a short `Quota` cooldown of the key during
  a call kept that call's failure from being counted, so a target that hung
  was never set aside.
- An `InvalidRequest` with status 404 moves on, in the `on_unsupported` group.
  The first text stopped the chain on every `InvalidRequest`, so a chain whose
  first target named a retired model failed every request and never reached
  its next target.
- An `Upstream` error without a status counts as the provider's fault.
- A call cut by a deadline counts toward health and latency only when it had
  the whole time of its step. A call that got what another left over says
  nothing about its target.
- A rejected key is always shown as `Auth`, whatever other cooldown overlaps.
- `max_cooldown_ms` bounds the doubling and `retry_after` only.
- When every target is cooling down, the one try has the usual retries and
  fallback rule, and no second target follows. The first text did not say.
- Health is per chain. The first text did not say.
- The two strategies are combined as point 4 says, and credentials are ordered
  only when reached. Ordered up front, some keys never got a first call.
- The `latency` strategy learns from failures: a target that never answered
  goes last, and a failure that is the provider's fault counts as a slow call
  that can never lower an average. In the first text only successes counted,
  so a target that never worked stayed first.
- An exploring request puts a target other than the fastest first, each in
  turn. The first text used round-robin order, which put the fastest first on
  some exploring requests.
- `chain_kind_mismatch` is a new error code.
- The registry says which kinds of chain a provider kind serves, and
  `check-config` refuses a chain that names one that cannot serve it.
- The display of a rejected key is stated as later work, because the dashboard
  is not built.
- Text longer than a target accepts is spoken in pieces. Retries are counted
  for each piece, so a long text does not use up the attempts of a target.
- The success of text in pieces is told once, at its end, and dated to its last
  call. Told per piece, each good piece cleared the failure count, and a
  target too slow for long text was never set aside.
- A cut during text in pieces counts with the time the first piece had, for
  the same reason: a late piece never has the whole time of its step.
- The latency of text in pieces is one value per text, the sum of its pieces.
  Per piece, a target that takes only short text looked faster than it is.
- Two ends of a request have their own codes: every target refused it by its
  limits, and every call failed with the same code. Both ended as
  `chain_exhausted`, which hid the cause.
- A request for which only rejected keys are left ends with `provider_auth`,
  not `chain_exhausted`. The first request after a key was rejected said so,
  and the next ones, for `auth_cooldown_ms`, gave a code that clients repeat.
- An error says whether the gateway itself refused to send the request, with
  a fixed reason. A log can so hold the reason without a provider's text.
- The limits that said there is no server are removed. The server is built.
