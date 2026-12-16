# speakmux Milestone 2c (HTTP Server and Public API) Implementation Plan

## Outcome: what differs from this plan

The plan below is kept as it was written. These things were built differently:

- `ProviderEntry` has `stt_models` and `tts_models`, not one `models`: a model is served only on the side that lists it. A Groq entry can narrow its manifest's list with them.
- `[server]` has five more settings: `header_read_timeout_ms`, `body_read_timeout_ms`, `write_timeout_ms`, `shutdown_grace_ms` and `max_connections`. `[chunking]` has `max_pieces`.
- Authentication on without a key does not stop `load`. `check-config` reports it as an error, and `serve` refuses it. An unset variable is reported by `check-config` and is not an error; `serve` refuses every unset gateway key and provider credential.
- `registry::models` returns a result, and `registry::direct_models` gives what `build_direct` takes. A direct model has one chain for each side it serves (`Direct`).
- Limits are checked once for each written target, before its credentials are ordered. A refusal is an attempt and not a call. Format names in a manifest have a fixed vocabulary, which `check-manifests` enforces.
- `split` takes a `NonZeroUsize`, treats `।` and `॥` as sentence ends without a space after them, and does not part a letter from its marks. A clip is measured by its bytes and not by its header.
- Health and the selector hear of text in pieces once, at its end. Retries are counted for each piece.
- `ChainError` has two more cases: `Refused`, when every target that could be asked refused the request, and `AllFailed`, when every call failed with one code.
- There are three more codes: `not_found`, `method_not_allowed` and `request_timeout`. A request without a key gets 401 on an unknown path too.
- The server has an accept loop of its own on hyper, because `axum::serve` has no time limit for headers. tower-http is not used.
- `serve` takes the text and the name of the file, not a `Config`, and binds its address before it asks for voices. Its stages are public: `check`, `Checked::bind`, `Checked::ready` and `run`.
- Stopping has a time limit, `shutdown_grace_ms`, and a second Ctrl+C ends the process at once. The plan let requests finish within their own deadline.
- `instructions` of a speech request are passed on, and `X-Speakmux-Ignored` names them when the target does not take them. `provider_auth` carries `x-should-retry: false`.
- `GET /v1/models/{model}` was added, and an entry of the list has `created` and `speakmux.kinds`. The voice list is in `voices.rs`.
- The log and the headers write a model only when it has the shape of a model name, and the log writes the path of the endpoint, not the path as sent.
- The live run covers more than Task 12 lists: both models of each side, text in pieces, a fallback and three refusals. Capabilities reached `done` on a run through the public API and a chain. The usage log and the playground, which the design also names, do not exist; the design now says that the run is made again with them.

**Goal:** `speakmux serve` starts an OpenAI-compatible gateway. Code written for the OpenAI audio API works against it by changing the base URL and the key. Requests are routed through the chains of plan 2b, with model limits enforced and long text split. A live run through the gateway with the official OpenAI Python SDK lets Groq's verified capabilities reach `done`.

**Architecture:** A new crate, `speakmux-server`, holds the axum application: routes, gateway-key check, error answers, headers and request logging. `speakmux-core` gains the server settings in `config`, a limits check and a text splitter, and audio joining for WAV and PCM; the engine checks each target's limits before calling it and speaks long text in pieces. `speakmux-providers` gives the server each provider kind's manifest (models and limits) and builds one chain per `provider/model` a request may name directly. The `speakmux` binary gains `serve`.

**Tech Stack:** Rust, axum, tower and tower-http (body limit), tokio, tracing and tracing-subscriber, subtle (constant-time comparison); Python with the official `openai` package for the live run only.

**Spec:** `docs/adr/0006-http-server-and-public-api.md`, `docs/adr/0005-routing-retries-and-health.md`, `docs/adr/0004-provider-layout-and-capability-evidence.md`, and `docs/design.md` sections 5.1, 5.2, 5.4 and 5.7. Voice aliases, per-language chain variants and language detection from the script of the text are plan 2d.

**Depends on:** pull request 5 (milestone 2b) merged; decision record 0006 accepted (its pull request merged).

## Global Constraints

- Every constraint of the milestone 2b plan still holds: Apache-2.0; no `unwrap`, `expect`, `panic!`, `todo!()`, `unimplemented!()` or `dbg!` outside tests; docs on every public item, with fallible functions saying how errors arise; clippy and rustdoc warnings are errors; LF line endings; conventional commits; no attribution lines; nothing committed mentions private projects, devices, local paths, credentials, AI assistants or the development process.
- **Every behaviour has a switch.** Authentication, chunking and provider-message logging have their own settings with defaults; no number from decision record 0006 is written in code except as the default of a configuration field.
- **A part that is off has no effect.** With chunking off, no text is split; with logging of provider messages off, none is written.
- **Nothing secret leaves the process.** No gateway key, provider key, provider error text, request body, audio or text to speak appears in an HTTP answer, a header or a log line, except a provider's error text in the log when `log_provider_messages = true`.
- **One place per rule.** Limits come from the manifests; the status of each error code comes from one table; the server holds no routing rule (the engine does).
- **No real network or keys in tests.** Server tests bind `127.0.0.1` on a port chosen by the system and call providers through replay servers. Live runs are separate, ignored or scripted, and never run in CI.
- Crate versions: the latest stable release at implementation time, confirmed in the crate's documentation before use. If `cargo deny check` rejects a new dependency, stop and report it; never edit `deny.toml` without the owner's decision.
- Files stay under about 400 lines and functions under about 50.
- Check list before every commit: `cargo fmt --all --check`; clippy with and without `--all-features`; tests with and without `--all-features`; `cargo check -p speakmux-core --locked`; rustdoc with `-D warnings`; `cargo deny check`; `cargo xtask check-manifests`; `cargo xtask gen-providers --check`.

## Review Focus

1. A request with no key, a wrong key, a key that differs in its last character, or a key sent another way than `Bearer` gets 401 `invalid_api_key`, and the comparison is constant-time. A configuration with authentication off and a non-loopback `listen` is refused at start. (Tasks 1, 6)
2. No answer and no log line contains a provider key, a gateway key, a provider's own error text (with `log_provider_messages` off), a provider URL, the request body, audio or the text to speak. Test with markers placed in every one of them. (Tasks 6, 9)
3. A body over `max_request_bytes`, a multipart request with the file part missing, twice, empty or huge, an unknown `response_format`, and a JSON body of the wrong shape each get a 4xx in the OpenAI error shape, and none reaches a provider. (Tasks 6, 7, 8)
4. Splitting text: pieces never exceed the limit, are never empty, break at sentence ends where possible (including `।`), and joining refuses audio of different sample rates, channels or sample sizes. A failed piece is retried alone. (Tasks 4, 5)
5. A `model` that names neither a chain nor an allowed `provider/model` gets 404 `model_not_found` and calls nothing; the set of direct models is fixed at start. (Tasks 2, 7)
6. Every gateway error code maps to the status, `type` and fixed message of decision record 0006, checked by an exhaustive table; 429 and 503 carry `Retry-After` when a cooldown end is known. (Task 9)
7. Stopping the server (Ctrl+C) lets requests in progress finish within their deadline and refuses new ones. (Task 6)

---

### Task 1: Server settings in the configuration

**Files:**
- Modify: `crates/speakmux-core/src/config/` (new tables and fields), its tests and fixtures
- Modify: `crates/speakmux/src/report.rs` and the `check-config` golden file

**Interfaces:**
- Produces: `ServerConfig { listen, max_request_bytes, default_speech_format, direct_deadline_ms, log_provider_messages, auth: AuthConfig }`, `AuthConfig { enabled, keys: Vec<SecretRef> }`, `ChunkingConfig { enabled }`, and `ProviderEntry.models: Vec<String>`, all with the defaults and ranges of decision record 0006 point 1. `Config` gains `server` and `chunking`.

- [ ] **Step 1: Write failing tests:** defaults when the sections are absent; each field's range; `listen` must parse as an address and port; authentication on with no key is an error; authentication off with a non-loopback `listen` is an error at the position of `listen`; `default_speech_format` must be a format name; `models` entries follow the model rule of plan 2b; a gateway key reference follows the `env:NAME` rule and is never echoed.
- [ ] **Step 2:** Implement. Reuse the `section!` macro where the table fits it, so `fields()` and the report cover new fields.
- [ ] **Step 3:** `check-config` prints the server settings, names each gateway key variable with "is set" or "is not set", and fails when authentication is on and a gateway key variable is not set (the server could not start).
- [ ] **Step 4: Run** the check list. **Commit** `feat(core): server, gateway key and chunking settings`.

### Task 2: Manifests for the server and direct models

**Files:**
- Modify: `crates/speakmux-providers/src/registry.rs` and the files beside it
- Test: `crates/speakmux-providers/tests/registry_models.rs`

**Interfaces:**
- Produces: `registry::manifest(kind) -> Option<&'static Manifest>` (each kind's `provider.toml`, embedded with `include_str!` and parsed once; a test proves every embedded manifest parses and equals the file the checker reads); `registry::models(entry: &ProviderEntry) -> Vec<ModelInfo>` with each model's id, kind and limits; `routing::chain::build_direct(config, providers, models) -> Result<BTreeMap<String, Chain>, Vec<ChainBuildError>>`, one one-step chain per allowed `provider/model` of the matching kind, with the gateway's routing sections and `direct_deadline_ms`.

- [ ] **Step 1: Write failing tests:** Groq's models come from its manifest; an `openai_compatible` entry's models come from `models`; a model listed in neither is not allowed; one direct chain per (entry, model); its targets expand to every key of the entry; a direct chain's name cannot collide with a configured chain's (a chain name has no `/`).
- [ ] **Step 2:** Implement. **Step 3: Run** the check list. **Commit** `feat(providers): model lists and limits from the manifests, and direct chains`.

### Task 3: Limits before a call

**Files:**
- Create: `crates/speakmux-core/src/routing/limits.rs` (a fifth part; it imports none of the other four)
- Modify: the engine and `Chain` building (a target carries its limits and voice list)
- Test: `crates/speakmux-core/tests/routing_limits.rs`, engine tests

**Interfaces:**
- Produces: `Limits { max_bytes, max_chars, max_clip_seconds, input_formats, output_formats }` and `fn check_stt(&Limits, &SttRequest) -> Result<(), ProviderError>`, `fn check_tts(&Limits, &TtsRequest, voices: Option<&[Voice]>, chunking: bool) -> Result<(), ProviderError>`. A refusal is a `ProviderError` of kind `InputTooLarge`, `UnsupportedFormat` or `UnsupportedCapability` with a fixed message naming the limit, so the fallback rule moves on.

- [ ] **Step 1: Write failing tests:** each limit refused and accepted at its edge; a WAV clip's length read from its header (including a header whose length fields are `0xFFFFFFFF`, as Groq's are); other formats are not decoded; a voice not in a target's list is refused; text over `max_chars` is refused when chunking is off and passed on when it is on; an engine test where the first target's limit is exceeded and the second answers, with no call to the first and an attempt of code `input_too_large` in the trace.
- [ ] **Step 2:** Implement. **Step 3: Run** the check list. **Commit** `feat(core): check a target's limits before calling it`.

### Task 4: Splitting text and joining audio

**Files:**
- Create: `crates/speakmux-core/src/speech/split.rs`, `crates/speakmux-core/src/speech/join.rs`
- Test: `crates/speakmux-core/tests/speech_split.rs`, `speech_join.rs`

**Interfaces:**
- Produces: `fn split(text: &str, max_chars: usize) -> Vec<&str>` following decision record 0006 point 6 (characters, not bytes); `fn join(pieces: &[Speech]) -> Result<Speech, ProviderError>` for WAV and PCM.

- [ ] **Step 1: Write failing tests:** English, Hindi with `।` and `॥`, Gujarati, text with no sentence end, a word longer than the limit, line breaks, leading and trailing spaces, exactly the limit, one character over; every piece within the limit, none empty, and the pieces joined back equal the input apart from the spaces at the breaks. For joining: two WAV pieces give one valid WAV whose sample count is the sum; Groq's streamed headers (`0xFFFFFFFF`) are read correctly and the joined header carries real lengths; different sample rate, channels or sample size is an error; PCM pieces concatenate; any other format is refused.
- [ ] **Step 2:** Implement without a new crate. **Step 3: Run** the check list. **Commit** `feat(core): split text at sentence ends and join WAV and PCM audio`.

### Task 5: Speaking long text in pieces

**Files:**
- Modify: the engine's text-to-speech call path
- Test: `crates/speakmux-core/tests/routing_engine_chunks.rs`

- [ ] **Step 1: Write failing tests** with the fake provider: text three times a target's `max_chars` makes three calls to the same target in order and returns the joined audio; a piece that fails with a retryable error is retried alone; a target that gives up on the second piece makes the chain move on and the next target speak the whole text; with `[chunking] enabled = false` the text is refused for that target; a format that cannot be joined is refused for that target with `input_too_large`; deadlines cover all pieces together; the trace has one attempt per call.
- [ ] **Step 2:** Implement in the engine, using `split`, `join` and the limits of Task 3. The engine still holds no rule of its own beyond composing the parts.
- [ ] **Step 3: Run** the check list and the engine tests 20 times. **Commit** `feat(core): speak text longer than a target accepts in pieces`.

### Task 6: The server crate, `serve`, keys and shutdown

**Files:**
- Create: `crates/speakmux-server/` (`lib.rs`, `app.rs`, `auth.rs`, `error.rs`, `log.rs`)
- Modify: `crates/speakmux/src/main.rs` (subcommand `serve`), workspace `Cargo.toml`
- Test: `crates/speakmux-server/tests/server_auth.rs`, `server_basics.rs`

**Interfaces:**
- Produces: `pub async fn serve(config: Config, env: &dyn SecretSource, shutdown: impl Future<Output = ()>) -> Result<(), ServeError>` and `pub fn app(state: AppState) -> axum::Router` (so tests can call the app without a socket where useful); `GET /health` returning `{"status":"ok"}`.

- [ ] **Step 1: Check** the axum, tower-http, tracing and subtle documentation for the versions you add; run `cargo deny check` after adding them, before writing code.
- [ ] **Step 2: Write failing tests:** Review Focus 1 and 7; `/health` without a key; a body over `max_request_bytes` gets 413 in the OpenAI shape; an unknown path gets 404 in the OpenAI shape; the server starts on a system-chosen port and stops when the shutdown future completes; `serve` refuses to start when a gateway key variable is not set, naming the variable and not a value.
- [ ] **Step 3:** Implement: build every chain and direct chain at start and share them; a request's deadline is its chain's; log lines as decision record 0006 point 5 says, through `tracing`, with no secret and no body. `speakmux serve [--config <PATH>]` reads the file, prints errors as `check-config` does, and stops on Ctrl+C.
- [ ] **Step 4: Run** the check list. **Commit** `feat(server): serve command with gateway keys, health and graceful shutdown`.

### Task 7: `POST /v1/audio/transcriptions`

**Files:**
- Create: `crates/speakmux-server/src/stt.rs`
- Test: `crates/speakmux-server/tests/server_stt.rs`

- [ ] **Step 1: Write failing tests** against replay servers serving Groq's recordings through `openai_compatible` entries: `json`, `text` and `verbose_json` answers in OpenAI's shapes; `language` and `prompt` passed on; `timestamp_granularities[]` honoured; a chain name and a direct `provider/model`; Review Focus 3 and 5; a text-to-speech chain gets 400 `chain_kind_mismatch`; the audio format is taken from the file part's name or content type and an unknown one gets 400 `unsupported_format`; headers of decision record 0006 point 5.
- [ ] **Step 2:** Implement. **Step 3: Run** the check list. **Commit** `feat(server): transcription endpoint`.

### Task 8: `POST /v1/audio/speech`

**Files:**
- Create: `crates/speakmux-server/src/tts.rs`
- Test: `crates/speakmux-server/tests/server_tts.rs`

- [ ] **Step 1: Write failing tests:** the recorded WAV comes back with the right content type; `response_format` absent uses `default_speech_format`; `speed` and `voice` passed on; the gateway extension field `language` passed on; long text is spoken in pieces through the server; Review Focus 3 and 5; a speech-to-text chain gets 400 `chain_kind_mismatch`.
- [ ] **Step 2:** Implement. **Step 3: Run** the check list. **Commit** `feat(server): speech endpoint`.

### Task 9: Error answers, `Retry-After` and per-attempt logging

**Files:**
- Modify: `crates/speakmux-server/src/error.rs`, `log.rs`; the trace types in `speakmux-core` if an attempt must carry its provider error for logging
- Test: `crates/speakmux-server/tests/server_errors.rs`

- [ ] **Step 1: Write failing tests:** Review Focus 2 and 6; one test per error code through a real request; `Retry-After` on 429 and 503 from the earliest quota cooldown end of the chain's targets; with `log_provider_messages` on, the provider's text appears in the log and still not in the answer. Capture log output in tests with a `tracing` subscriber that writes to memory.
- [ ] **Step 2:** Implement the table of decision record 0006 point 4 as one exhaustive `match` over every code. If attempts must carry the provider error, keep its `Display` and `Debug` free of the provider's text and expose the text only through a method the logger calls when the switch is on.
- [ ] **Step 3: Run** the check list. **Commit** `feat(server): error answers in the OpenAI shape and per-attempt logging`.

### Task 10: `GET /v1/models` and `GET /v1/audio/voices`

**Files:**
- Create: `crates/speakmux-server/src/models.rs`
- Test: `crates/speakmux-server/tests/server_models.rs`

- [ ] **Step 1: Write failing tests:** `/v1/models` lists every chain and every direct `provider/model` in OpenAI's list shape (`{"object":"list","data":[{"id","object":"model","owned_by"}]}`), with `owned_by` the provider entry or `speakmux` for a chain; `/v1/audio/voices?model=<provider/model>` lists that target's voices; with a chain it lists each target's voices, grouped by target; an unknown model gets 404; a speech-to-text model gets 400.
- [ ] **Step 2:** Implement. **Step 3: Run** the check list. **Commit** `feat(server): model and voice lists`.

### Task 11: End-to-end through the server, offline

**Files:**
- Create: `crates/speakmux-server/tests/server_end_to_end.rs`

- [ ] **Step 1:** One test starts the real server on a system-chosen port with a configuration text, two `openai_compatible` entries pointing at replay servers with Groq's recordings, a chain and a gateway key; then calls it over HTTP with `reqwest` as a client would: a rejected provider key falls back, a transcription and a speech request succeed, the headers name the answering target, `/v1/models` lists what the configuration says, and a second request skips the cooling target.
- [ ] **Step 2: Run** the check list and this test 20 times. **Commit** `test(server): a request through the running server`.

### Task 12: Live run with the OpenAI Python SDK

**Files:**
- Create: `scripts/e2e/openai_sdk.py`, `scripts/e2e/requirements.txt` (the `openai` package, version pinned), `scripts/e2e/README.md`
- Modify: `crates/speakmux-providers/src/groq/provider.toml`, `docs/providers/groq.md`, `PROVIDERS.md`

- [ ] **Step 1:** The script takes the gateway's base URL and key from the environment, and uses the official client exactly as an OpenAI user would (`OpenAI(base_url=..., api_key=...)`): a transcription of `testdata/audio/en-weather.wav` in `json` and `verbose_json` with word timings, with `language` and with `prompt`; a speech request; the model list. It prints one line per check, pass or fail, and exits non-zero on any failure. It never prints a key.
- [ ] **Step 2:** The maintainer runs it once against a local `speakmux serve` configured with Groq (key from the environment), in a Python virtual environment outside the repository, sequentially, and stops at the first rate-limit answer.
- [ ] **Step 3:** For each Groq capability whose live check and end-to-end check both passed, set the status to `done` with `live_verified` set to the run's date and a note saying it passed end to end through the gateway with the OpenAI Python SDK. Leave every other status as it is. Update `docs/providers/groq.md`, run `cargo xtask gen-providers`, run the check list. **Commit** `feat(providers): Groq capabilities verified end to end through the gateway`.

### Task 13: Accept the record and document the server

**Files:**
- Modify: `docs/adr/0006-http-server-and-public-api.md`, `docs/adr/README.md`, `docs/design.md`, `docs/configuration.md`, `docs/routing.md`, `README.md`, `CHANGELOG.md`, `CONTRIBUTING.md`
- Create: `docs/api.md`

- [ ] **Step 1:** Set the record's status to accepted with the merge date of its pull request, and correct anything the build showed to be different, with a "Changes since this record was first accepted" section as record 0005 has.
- [ ] **Step 2:** `docs/api.md`: each endpoint, its fields, an example with `curl` and with the OpenAI Python SDK, the error table, the headers, and what is not supported yet (voice aliases, language detection, streaming). `docs/configuration.md`: the new sections, held to the code by the existing defaults test. `README.md`: a quick start that runs `speakmux serve` and calls it. `design.md` sections 5.1, 5.4 and 9: what is built.
- [ ] **Step 3: Run** the check list; every command in a document is one that was run. **Commit** `docs: accept decision record 0006 and document the server`.
