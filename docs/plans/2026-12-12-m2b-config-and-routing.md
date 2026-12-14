# speakmux Milestone 2b (Configuration and Routing) Implementation Plan

## Outcome: what differs from this plan

The plan below is kept as it was written. These things were built differently:

- `load` and `registry::targets` return every problem of a file as a list (`ConfigErrors`, `RegistryErrors`), not the first one.
- A chain's routing tables are override types (`RetryOverride` and so on) with every field optional, merged field by field; not `Option<RetryConfig>`.
- A chain's `kind` and `deadline_ms` are required. Every number has an upper bound, `explore_one_in` starts at 2, and an entry written twice is an error.
- The registry is `registry.rs` with two files beside it, not a folder: every folder under `src/` of the provider crate is a provider. It also has `check`, `sides` and `Targets::providers`.
- `RandomJitter` uses the standard library's random hasher state; no crate was added.
- `TargetId` lives in `routing::target`, prints as `provider/model` with `#N` for a later credential, and `expand` gives the targets a written target stands for.
- The health tracker takes the time a call began: `record_success(target, started, now)`, `record_failure(target, error, started, now)`, and `record_cut` for a call the engine cut. `State::worth_a_try` says which target to try when all cool down.
- Quota and auth cooldowns are kept per key, for every model; failures in a row per target. A success also ends a running cooldown.
- The selector has `record_failure` and `record_cut`: the `latency` strategy learns from failures, and a failure never lowers an average. An exploring request puts a target other than the fastest first; it does not use round-robin order.
- The retry policy needs a wait to end before the deadline, and does not wait for a provider's `retry_after` above `max_delay`.
- The engine's public data is `Provider` and `Providers`, not `Target`. `ChainError` has a fourth case, `WrongKind`, with the code `chain_kind_mismatch`, and building a chain can fail with `ChainBuildError`.
- A step's strategy orders its written targets and the provider entry's strategy orders its credentials, when a request reaches them.
- `ProviderError::is_providers_fault` is the one rule for "the provider's fault", used by health and by the engine for the selector.
- The engine is `engine.rs` and `engine/run.rs`, with the private modules `call` and `pick`; health is `health.rs` and `health/record.rs`. The tests are in more files than the plan names.
- `check-config` also checks provider kinds, base URLs and which kinds of chain a provider serves. Running `speakmux` without a command prints the help and exits with 2.
- The through-the-stack test uses `openai_compatible` entries with a `base_url`, serving Groq's recordings: a `groq` entry has a fixed address.
- `speakmux check-config` validates a file and prints a report. It does not call the engine, which is reached from tests only; the Goal line below says otherwise.
- Decision record 0005 was accepted and the design updated at the end, not first. The record was corrected to match what was built; its last section lists the changes.

**Goal:** A request can be routed through a configured chain of providers, with retries, fallback, selection strategies and health cooldowns, each behind its own switch. There is still no HTTP server; the engine is called from tests and from `speakmux check-config`.

**Architecture:** `speakmux-core` gains two modules. `config` reads `config.toml` into typed values, rejects anything it does not understand, and works out the effective switches of each chain. `routing` holds four small parts (retry policy, fallback rule, health tracker, selector) and one engine that composes them. `speakmux-providers` gains a registry that builds providers from configuration entries. The `speakmux` binary gains `check-config`.

**Tech Stack:** Rust, tokio (time, with paused time in tests), serde, toml (with spans for error positions), async-trait. No new heavy dependency.

**Spec:** `docs/adr/0005-routing-retries-and-health.md` and `docs/design.md` sections 5.3 and 5.4. This plan is the second part of milestone 2. The third part, plan 2c, adds limits and chunking, the HTTP server, the public API and the end-to-end run that lets a capability reach `done`.

**Depends on:** pull request 3 (milestone 2a) merged, and decision record 0005 accepted (pull request 4 merged).

## Global Constraints

- Every constraint of the milestone 2a plan still holds: Apache-2.0; no `unwrap`, `expect`, `panic!`, `todo!()`, `unimplemented!()` or `dbg!` outside tests; docs on every public item, with fallible functions saying how errors arise; clippy and rustdoc warnings are errors; LF line endings; conventional commits; no attribution lines in commits or pull requests; nothing committed mentions private projects, devices, local paths or credentials.
- **Every behaviour has a switch.** Retry, fallback, health and each strategy are configured in their own section, each with `enabled` where the record gives one. No number from decision record 0005 is written in code except as the default of a configuration field.
- **A part that is off has no effect.** With a part disabled, the engine must behave exactly as if that part's code did not exist: no waiting, no state kept, no call skipped. Each part has a test for this.
- **One part, one module, one interface.** `routing::retry`, `routing::fallback`, `routing::health` and `routing::select` do not import each other. Only `routing::engine` knows all four. A part is tested without the engine.
- **No real time and no real randomness in tests.** The engine takes a clock and a random source as inputs. Tests use tokio's paused time and a fixed random source, so no test sleeps and none is flaky.
- **Configuration errors are never ignored.** An unknown key, a value out of range, a chain that names a missing provider, or a secret that cannot be found stops loading, with the file position and what is allowed.
- A credential is read from the environment by reference (`env:NAME`). The configuration types never hold or print the secret value; `Debug` on any configuration value shows the reference, not the secret.
- Tests run without any provider key and without network access.
- Crate versions: the latest stable release at implementation time, confirmed in the crate's documentation before use. If `cargo deny check` rejects a new dependency, stop and report it.
- Files stay under about 400 lines and functions under about 50.

## Review Focus

1. Paused-time tests: a retry wait, a step deadline and a cooldown each expire at exactly the configured time, and the engine makes no call after the overall deadline. (Tasks 4, 6, 8)
2. With `[retry]`, `[fallback]` and `[health]` off and strategy `ordered`, a chain makes exactly one call to its first target and returns that result, success or error. (Task 8)
3. `InvalidRequest` stops a chain at once, even with fallback on and other targets available. (Task 5)
4. When every target is cooling down, the chain tries the one whose cooldown ends soonest, never one cooling down for a rejected key, and returns `chain_exhausted` when only rejected keys remain. (Tasks 6, 8)
5. The `chain_exhausted` message lists each attempt's target and error code and never a credential, a URL or a provider's raw message. (Task 8)
6. A configuration file with a secret written in plain text in a credential field (not `env:NAME`) is rejected with a message that does not repeat the value. (Task 2)
7. The `latency` strategy with one fast and one slow target: after measurements exist, the fast one is tried first in about nine requests of ten, and the slow one is still measured from time to time. (Task 7)

---

### Task 1: Accept the record and update the design

**Files:**
- Modify: `docs/adr/0005-routing-retries-and-health.md`, `docs/adr/README.md`, `docs/design.md`

- [ ] **Step 1:** Set the record's status to "Accepted" with the date pull request 4 was merged, and remove "(proposed)" from its line in the README list and from `docs/design.md` section 5.3.
- [ ] **Step 2:** In `docs/design.md` section 9, split step 2 into what is done (2a), this plan (2b: configuration and routing) and plan 2c (limits and chunking, HTTP server, public API, end-to-end run). In section 5 move "chain engine" and "config schema" in the crate table to match where this plan puts them.
- [ ] **Step 3: Commit** `docs: accept decision record 0005 and split the rest of milestone 2`.

### Task 2: Configuration schema

**Files:**
- Create: `crates/speakmux-core/src/config/mod.rs`, `types.rs`, `routing.rs`, `secret.rs`, `load.rs`, `error.rs`
- Test: `crates/speakmux-core/tests/config_load.rs`, `config_errors.rs`, fixtures under `crates/speakmux-core/tests/fixtures/config/`

**Interfaces:**
- Produces, under `speakmux_core::config`:
  - `pub struct Config { pub providers: BTreeMap<String, ProviderEntry>, pub chains: BTreeMap<String, ChainConfig>, pub retry: RetryConfig, pub fallback: FallbackConfig, pub health: HealthConfig, pub latency: LatencyConfig }`.
  - `pub struct ProviderEntry { pub kind: String, pub base_url: Option<Url>, pub credentials: Vec<SecretRef>, pub strategy: Strategy }`. `kind` defaults to the entry's name, as record 0004 says.
  - `pub struct ChainConfig { pub kind: ChainKind, pub deadline_ms: u64, pub steps: Vec<StepConfig>, pub retry: Option<RetryConfig>, pub fallback: Option<FallbackConfig>, pub health: Option<HealthConfig>, pub latency: Option<LatencyConfig> }`, with `pub enum ChainKind { Stt, Tts }`.
  - `pub struct StepConfig { pub targets: Vec<TargetRef>, pub strategy: Strategy, pub deadline_ms: Option<u64> }` and `pub struct TargetRef { pub provider: String, pub model: String }`, parsed from `provider/model`.
  - `pub enum Strategy { Ordered, RoundRobin, Latency }`, default `Ordered`.
  - `RetryConfig`, `FallbackConfig`, `HealthConfig`, `LatencyConfig` with the fields and defaults of the table in record 0005 point 8. Each implements `Default`.
  - `pub struct SecretRef` (an `env:NAME` reference) with `pub fn resolve(&self, env: &dyn SecretSource) -> Result<Credential, ConfigError>`; `pub trait SecretSource`; `pub struct ProcessEnv`.
  - `pub fn load(text: &str, file_name: &str) -> Result<Config, ConfigError>`.
  - `pub struct Effective { pub retry: RetryConfig, pub fallback: FallbackConfig, pub health: HealthConfig, pub latency: LatencyConfig }` and `impl Config { pub fn effective(&self, chain: &str) -> Option<Effective> }`: the chain's value where set, the gateway's otherwise.
  - `pub struct ConfigError` with the file name, line and column when known, a stable `kind`, and a message.

- [ ] **Step 1: Write failing tests:**
  - the example from record 0005 point 7 loads, and every field has the value written or its default;
  - an empty file loads to a configuration with no providers, no chains and every default;
  - `effective` returns the chain's override for one section and the gateway's value for the others;
  - one test per error, each asserting the kind and the line: unknown key; unknown strategy; `max_attempts = 0`; a delay or cooldown of zero where the record needs a positive value; `base_delay_ms` above `max_delay_ms`; `weight` outside 0 to 1; a target without a `/`; a target naming a provider that is not configured; a step with no targets; a chain with no steps; a step deadline above the chain deadline; an entry name with a character record 0004 forbids; a provider with no credentials;
  - Review Focus 6: a credential that is not `env:NAME` is rejected and the message does not contain the value;
  - `Debug` of a `Config` shows `env:NAME` and nothing resolved.
- [ ] **Step 2: Run** `cargo test -p speakmux-core`. Expected: fail.
- [ ] **Step 3: Implement.** Use `#[serde(deny_unknown_fields)]` on every table. Take positions from `toml`'s spans.
- [ ] **Step 4: Run** the full check list. Expected: all pass.
- [ ] **Step 5: Commit** `feat(core): configuration schema with a switch for every routing behaviour`.

### Task 3: Provider registry

**Files:**
- Create: `crates/speakmux-providers/src/registry.rs`
- Modify: `crates/speakmux-providers/src/lib.rs`, `crates/speakmux-providers/src/groq/mod.rs`, `crates/speakmux-providers/src/openai_compatible/mod.rs`
- Test: `crates/speakmux-providers/src/registry/tests.rs`

**Interfaces:**
- Consumes: `Config`, `ProviderEntry`, `SecretSource` from Task 2; `ProviderContext`, `http_client`.
- Produces:
  - `pub struct Built { pub stt: Option<Arc<dyn SttProvider>>, pub tts: Option<Arc<dyn TtsProvider>> }`.
  - `pub fn build(kind: &str, base_url: Option<&Url>, context: ProviderContext) -> Result<Built, RegistryError>`: `groq` and `openai_compatible` today. `openai_compatible` needs `base_url`; `groq` refuses one.
  - `pub fn kinds() -> &'static [&'static str]`: the kinds the registry knows, for error messages and `check-config`.
  - `pub fn targets(config: &Config, env: &dyn SecretSource) -> Result<Targets, RegistryError>`: for each provider entry and each credential, one built provider, addressed as `(entry name, credential index)`.

- [ ] **Step 1: Write failing tests:** each kind builds; an unknown kind is an error that lists the known kinds; `openai_compatible` without a base URL and `groq` with one are errors; an entry with two credentials gives two targets whose requests carry different keys (assert with the replay server); a missing environment variable is an error that names the variable and not a value.
- [ ] **Step 2: Run** `cargo test -p speakmux-providers`. Expected: fail.
- [ ] **Step 3: Implement.** Adding a provider later is one line in the registry's table.
- [ ] **Step 4: Run** the full check list. Expected: all pass.
- [ ] **Step 5: Commit** `feat(providers): registry that builds providers from configuration`.

### Task 4: Retry policy

**Files:**
- Create: `crates/speakmux-core/src/routing/mod.rs`, `retry.rs`, `time.rs`
- Test: `crates/speakmux-core/tests/routing_retry.rs`

**Interfaces:**
- Produces:
  - `pub trait Jitter: Send + Sync { fn fraction(&self) -> f64; }` (a value from 0 to 1), with `pub struct RandomJitter` and, for tests, `pub struct FixedJitter(pub f64)`.
  - `pub struct RetryPolicy` built from `RetryConfig`, with `pub fn next_wait(&self, attempts_made: u32, error: &ProviderError, time_left: Duration, jitter: &dyn Jitter) -> Option<Duration>`: `None` means do not retry.

Rules, from record 0005 point 3: `None` when disabled, when `attempts_made` has reached `max_attempts`, when the error is not retryable, when a `Quota` error has no `retry_after`, or when the wait would not fit in `time_left`. Otherwise the provider's `retry_after` when present and `honor_retry_after` is on, else `fraction × min(max_delay, base_delay × 2^(attempts_made-1))`.

- [ ] **Step 1: Write failing tests,** one per rule above, plus: the wait doubles per attempt and stops at `max_delay`; a large attempt number does not overflow; with `honor_retry_after` off the computed wait is used for a 5xx and a `Quota` error is not retried.
- [ ] **Step 2: Run.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the full check list. Expected: all pass.
- [ ] **Step 5: Commit** `feat(core): retry policy with exponential backoff`.

### Task 5: Fallback rule

**Files:**
- Create: `crates/speakmux-core/src/routing/fallback.rs`
- Test: `crates/speakmux-core/tests/routing_fallback.rs`

**Interfaces:**
- Produces: `pub enum Outcome { MoveOn, Stop }` and `pub struct FallbackRule` built from `FallbackConfig`, with `pub fn after(&self, error: &ProviderError) -> Outcome`.

Rules, from record 0005 point 2 and point 8: `InvalidRequest` is always `Stop`. With the rule disabled, everything is `Stop`. Otherwise each error kind belongs to one group (`on_auth`, `on_quota`, `on_too_large`, `on_unsupported`, `on_provider_error`), and the outcome is `MoveOn` when that group is on. The mapping from `ErrorKind` to group is an exhaustive `match`, so a new kind does not compile until it is placed.

- [ ] **Step 1: Write failing tests:** a table over every `ErrorKind` with all groups on; each group switched off alone; the rule disabled; Review Focus 3.
- [ ] **Step 2 to 4:** run, implement, run the full check list.
- [ ] **Step 5: Commit** `feat(core): fallback rule with a switch per error group`.

### Task 6: Health tracker

**Files:**
- Create: `crates/speakmux-core/src/routing/health.rs`
- Test: `crates/speakmux-core/tests/routing_health.rs`

**Interfaces:**
- Produces:
  - `pub struct TargetId { pub provider: String, pub credential: usize, pub model: String }`.
  - `pub struct HealthTracker` built from `HealthConfig`, safe to share between tasks, with:
    - `pub fn record_success(&self, target: &TargetId)`;
    - `pub fn record_failure(&self, target: &TargetId, error: &ProviderError, now: Instant)`;
    - `pub fn state(&self, target: &TargetId, now: Instant) -> State`, where `pub enum State { Available, CoolingDown { until: Instant, cause: Cause } }` and `pub enum Cause { Quota, Auth, Failures }`.

Rules, from record 0005 point 5. A tracker that is disabled records nothing and always answers `Available`.

- [ ] **Step 1: Write failing tests** with explicit `Instant` values: each cause starts its cooldown and ends it at the configured time; a quota cooldown uses `retry_after` when given; the failure cooldown starts only at the threshold, doubles on each repeat and stops at the maximum; a success clears the count and the doubling; errors that are not the provider's fault (`InvalidRequest`, the `Unsupported` kinds, `InputTooLarge`) never count; the first call after a cooldown that fails starts it again; a disabled tracker keeps no state (assert its map stays empty); two targets do not affect each other.
- [ ] **Step 2 to 4:** run, implement, run the full check list.
- [ ] **Step 5: Commit** `feat(core): health tracker with cooldowns`.

### Task 7: Selector

**Files:**
- Create: `crates/speakmux-core/src/routing/select.rs`
- Test: `crates/speakmux-core/tests/routing_select.rs`

**Interfaces:**
- Produces:
  - `pub struct Selector` built from a `Strategy` and `LatencyConfig`, safe to share, with `pub fn order(&self, targets: &[TargetId], jitter: &dyn Jitter) -> Vec<usize>` (indexes into `targets`, each exactly once) and `pub fn record(&self, target: &TargetId, latency: Duration)`.

Rules, from record 0005 point 4. `Ordered` returns `0..n` and `record` does nothing. `RoundRobin` starts one place further on each call. `Latency` puts unmeasured targets first in written order, then measured ones fastest first; one call in `explore_one_in`, chosen with `jitter`, uses round-robin order.

- [ ] **Step 1: Write failing tests:** each strategy's order over several calls; the moving average after a known series of values; Review Focus 7 with a fixed series of jitter values; every returned order is a permutation; an empty and a one-item list; concurrent calls to `RoundRobin` from several tasks give each start position equally often.
- [ ] **Step 2 to 4:** run, implement, run the full check list.
- [ ] **Step 5: Commit** `feat(core): ordered, round-robin and latency selection`.

### Task 8: The chain engine

**Files:**
- Create: `crates/speakmux-core/src/routing/engine.rs`, `chain.rs`, `trace.rs`
- Test: `crates/speakmux-core/tests/routing_engine.rs`, `routing_engine_off.rs`, `crates/speakmux-core/tests/routing_fake/mod.rs`

**Interfaces:**
- Consumes: Tasks 2 and 4 to 7.
- Produces:
  - `pub struct Target { pub id: TargetId, pub stt: Option<Arc<dyn SttProvider>>, pub tts: Option<Arc<dyn TtsProvider>> }`.
  - `pub struct Chain` built from a `ChainConfig`, its `Effective` switches and its targets.
  - `pub struct Attempt { pub target: TargetId, pub outcome: Result<(), &'static str>, pub latency: Duration }` (the error is the stable code) and `pub struct Routed<T> { pub value: T, pub target: TargetId, pub attempts: Vec<Attempt> }`.
  - `pub enum ChainError { Stopped { error: ProviderError, attempts: Vec<Attempt> }, Exhausted { attempts: Vec<Attempt> }, Deadline { attempts: Vec<Attempt> } }`, with `code()` giving the provider's code, `chain_exhausted` or `provider_timeout`.
  - `impl Chain { pub async fn transcribe(&self, request: SttRequest, jitter: &dyn Jitter) -> Result<Routed<Transcript>, ChainError>; pub async fn synthesize(&self, request: TtsRequest, jitter: &dyn Jitter) -> Result<Routed<Speech>, ChainError>; }`. The request's `model` is replaced by each target's model.

The engine holds no rule of its own beyond composing the four parts and enforcing the two deadlines with `tokio::time`. Both request kinds share one generic loop.

- [ ] **Step 1: Write a fake provider** for tests that answers from a script (a list of results and delays) and counts its calls.
- [ ] **Step 2: Write failing tests,** all with paused time:
  - success on the first target; failure then success on the second target of a step; failure of a whole step then success on the next;
  - a retryable error is retried after the policy's wait, then succeeds, with two attempts in the trace;
  - Review Focus 1, 2, 4 and 5, one test each;
  - a target that is cooling down is skipped without a call and without an entry in the trace;
  - a step deadline cuts a slow call and the chain moves on; the overall deadline ends the chain with `Deadline`;
  - latency is recorded for the selector only on success; health is recorded on success and on failure;
  - `routing_engine_off.rs`: for each of retry, fallback and health, the part switched off alone, asserting the behaviour the record's point 8 table gives.
- [ ] **Step 3: Run.** Expected: fail.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run** the full check list. Expected: all pass.
- [ ] **Step 6: Commit** `feat(core): chain engine that composes retry, fallback, health and selection`.

### Task 9: `speakmux check-config`

**Files:**
- Modify: `crates/speakmux/src/main.rs` and its modules, `crates/speakmux/Cargo.toml`
- Test: `crates/speakmux/tests/check_config.rs`, fixtures

**Interfaces:**
- Consumes: `config::load`, `Config::effective`, `registry::kinds`.
- Produces: `speakmux check-config [--config <path>]`. Exit 0 and a report when the file is valid; exit 1 and each error with its position otherwise. The report lists every provider entry (kind, number of credentials, strategy), and for every chain its steps, targets, strategies, deadlines and the effective value of every switch, marking the ones that differ from the default. It never resolves or prints a secret, and it says which environment variables the file refers to and whether each is set.

- [ ] **Step 1: Write failing tests** that run the built binary on fixtures: a valid file (compare the report with a golden file); a file with two errors (both reported, exit 1); a missing file; a file referring to an unset variable (reported as not set, still exit 0, because the check may run on another machine).
- [ ] **Step 2 to 4:** run, implement, run the full check list.
- [ ] **Step 5: Commit** `feat(cli): check-config prints the effective routing switches`.

### Task 10: Through-the-stack test and documents

**Files:**
- Create: `crates/speakmux-providers/tests/routing_groq.rs`
- Create: `docs/configuration.md`, `docs/routing.md`
- Modify: `README.md`, `CHANGELOG.md`, `CONTRIBUTING.md`

- [ ] **Step 1: Write the test.** A configuration text is loaded, the registry builds its targets against replay servers, and a chain runs: a first target that answers 401 (Groq's recorded `error_auth`) and a second that answers Groq's recorded transcription. Assert the transcript, two attempts, the first target cooling down for a rejected key, and that a second request skips it. This uses real configuration, the real registry, the real adapter and real recorded answers; only the network is replaced.
- [ ] **Step 2: Write `docs/configuration.md`:** every section and field with its default, allowed values and one example; how secrets are referenced; how to check a file. Generate the table of defaults from the code in a test that fails when the page and the code disagree.
- [ ] **Step 3: Write `docs/routing.md`:** what happens to a request, in plain steps, with one worked example per behaviour and what each switch changes when off.
- [ ] **Step 4: Update** `README.md` (status section), `CHANGELOG.md` and `CONTRIBUTING.md` (where routing parts live and how to add a strategy).
- [ ] **Step 5: Run** the full check list. Expected: all pass.
- [ ] **Step 6: Commit** `docs: configuration and routing guides`.
