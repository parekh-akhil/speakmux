# speakmux Milestone 2a (Provider Interface and Groq) Implementation Plan

## Outcome: what differs from this plan

The plan below is kept as it was written. These things were built differently:

- `testdata/audio/` holds ten test clips in English, Hindi and Gujarati, not one `en-hello.wav`.
- The quota recording is built from Groq's documented answer and says so in its `note` field.
- `Recording` has a `note`. `save` takes the credential and refuses a response that holds it.
- The kit has a capture server (`capture`, `CaptureServer`) that a live test records through.
- The checks take case values, `SttCase` and `TtsCase`, not a model and a clip.
- `provider_conformance!` generates `#[test]` functions and may be called several times, each time in a module of its own. The test names are unchanged.
- `OpenAiCompatible::new` takes `VendorOptions` (voices, unsupported capabilities, PCM sample rate), not a voice list.
- Groq's `provider(context)` returns a `Result`, and `provider_at(base_url, context)` exists for tests.
- `Credential::new` trims the whitespace around the value. `http_client()` exists and builds the HTTP client; `ProviderContext::new` builds a context.
- `stt.language_detect` is `planned`. Observed on 2026-12-11: a plain answer names no language, and a `verbose_json` answer names it as a word (`English`), not as a code.
- Groq text to speech is `planned`: Groq requires the terms of its speech models to be accepted first, so no speech request was answered.
- The note on the `planned` capabilities of `openai_compatible` does not claim verification: no self-hosted server has been tested.
- The licence check covers six release platforms: Linux, macOS and Windows, each on x86_64 and arm64.

**Goal:** A provider interface that a real vendor passes: the speech types and traits, a shared conformance kit, the OpenAI-compatible adapter, and Groq as the first provider, checked against recorded and live Groq responses.

**Architecture:** `speakmux-core` gains the speech request and response types, the `SttProvider` and `TtsProvider` traits, one error type, and a test kit that replays recorded provider responses. `speakmux-providers` gains `openai_compatible` (shared adapter code) and `groq` (a manifest, a few lines of code, recordings and tests). The manifest schema and `cargo xtask check-manifests` change as decision record 0004 describes: evidence comes from the compiled test list.

**Tech Stack:** Rust, tokio, reqwest (rustls), async-trait, bytes, serde_json, secrecy, url; wiremock for tests.

**Spec:** `docs/design.md` sections 5.1, 5.2 and 7, and `docs/adr/0004-provider-layout-and-capability-evidence.md`. This plan is the first half of milestone 2 in the design's order of work. The second half (config, chain engine, limits and chunking, the HTTP server and the public API) is plan 2b.

**Depends on:** decision record 0004 being accepted (pull request 2 merged).

## Global Constraints

- Every constraint of the milestone 1 plan still holds: Apache-2.0; no `unwrap`, `expect`, `panic!`, `todo!()`, `unimplemented!()` or `dbg!` outside tests; docs on every public item, with fallible functions saying how errors arise; clippy and rustdoc warnings are errors; LF line endings; conventional commits; no attribution lines in commits or pull requests.
- Tests run without any provider key and without network access. Live tests are `#[ignore]`, named `live_...`, and read the key from an environment variable. CI never runs them.
- A credential is held in `secrecy::SecretString`. It never appears in a `Debug` or `Display` output, an error message, a log line or a recording.
- A recording is a real provider response captured with the maintainer's own account. Request headers are not stored. Response headers are stored only from this allow-list: `content-type`, `retry-after`, and names starting with `x-ratelimit-`.
- A capability is `partial` at the end of this plan at best. `done` needs an end-to-end run through the gateway, which does not exist until plan 2b.
- Crate versions: the latest stable release at implementation time, confirmed in the crate's documentation before use. Starting points checked on 2026-12-11: tokio 1.54, reqwest 0.13, async-trait 0.1.92, bytes 1.12, serde_json 1.0, secrecy 0.10, url 2.5, wiremock 0.6.
- If `cargo deny check` rejects a licence that a new dependency brings in, stop and report it. Do not add a licence to `deny.toml` without the owner's decision.
- Facts about Groq in this plan were read from Groq's documentation on 2026-12-11. Confirm each against the live API in Task 6 and record what differs in the manifest notes.

## Review Focus

1. A provider answers an error with a body that is not JSON (an HTML gateway page, an empty body): the adapter returns an `Upstream` error with the status, and does not panic or return `InvalidResponse`. (Task 5)
2. A 429 with no `retry-after`, or with one that is not a number: a `Quota` error with `retry_after` of `None`. (Task 5)
3. A 200 whose body lacks `text`, or a speech response whose content type is JSON: `InvalidResponse`, with a message that does not include the body. (Task 5)
4. A request that times out or cannot connect: `Timeout` or `Transport`, both retryable; the error text does not contain the credential or the full URL query. (Task 5)
5. `speakmux-providers` does not compile: `check-manifests` reports one finding that says the test list could not be read, and exits non-zero. It does not report every capability as missing. (Task 2)

---

### Task 1: Manifest schema for decision record 0004

**Files:**
- Modify: `crates/speakmux-core/src/manifest/types.rs`, `validate.rs`, `capability.rs`, `mod.rs`
- Modify: `crates/speakmux-core/tests/` (parse and validation tests, fixtures)
- Modify: `crates/speakmux-providers/template/provider.toml`

**Interfaces:**
- Produces:
  - `Section` gains `unsupported_reason: Option<String>`.
  - `Manifest.stt` and `Manifest.tts` stay `Option<Section>` for parsing; validation requires both.
  - `Model` gains `capabilities: BTreeMap<String, Capability>` (default empty) and `live_verified: Option<Date>`.
  - `pub enum Evidence { Test, Recordings, LiveTest, Page }` and `pub fn evidence(section: SectionName, key: &str) -> Option<Evidence>` in `capability.rs`, following the table in record 0004. `pub enum SectionName { Stt, Tts, Common }`.
  - `pub fn effective_status(manifest: &Manifest, model: &Model, key: &str) -> Option<Status>`: the model's override if present, otherwise the provider's status for the model's kind.
  - New `Rule` variants: `MissingSection`, `ReasonWithContent`, `ModelOverrideUnknown`, `ModelOverrideDone`, `ModelOverrideNoteRequired`.

- [ ] **Step 1: Write failing tests**, one per rule, each asserting the rule and the key of the single violation:
  - a manifest without `[tts]` gives `MissingSection` with key `tts`;
  - `[tts]` with both `unsupported_reason` and a capability gives `ReasonWithContent`; so does `unsupported_reason` plus a model of kind `tts`;
  - `unsupported_reason = ""` gives `ReasonWithContent` (an empty reason is no reason);
  - a model override with a key not valid for the model's kind gives `ModelOverrideUnknown`;
  - a model override with `status = "done"` gives `ModelOverrideDone`;
  - a model override of `unsupported` without a note gives `ModelOverrideNoteRequired`;
  - a section with `unsupported_reason` is exempt from `MissingCapability` and `SectionWithoutModel`;
  - `effective_status` returns the override when present and the provider status otherwise.
- [ ] **Step 2: Run** `cargo test -p speakmux-core`. Expected: the new tests fail to compile or fail.
- [ ] **Step 3: Implement** the types, `evidence`, `effective_status` and the rules. Remove `NoSpeechSection`, which `MissingSection` replaces. Change `LiveVerifiedRequired` so that it applies only to capabilities whose evidence is `Test` or `LiveTest`; a `done` capability with `Recordings` or `Page` evidence needs no date.
- [ ] **Step 4: Update the template** so it has both sections, shows one commented model override, and shows the `unsupported_reason` form in a comment.
- [ ] **Step 5: Run** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test -p speakmux-core`. Expected: all pass.
- [ ] **Step 6: Commit** `feat(core): manifest schema for per-model status and stated unsupported sides`.

### Task 2: Evidence from the compiled test list

**Files:**
- Create: `xtask/src/testlist.rs`
- Modify: `xtask/src/check.rs`, `xtask/src/generate.rs`, `xtask/src/cli.rs`, `xtask/src/lib.rs`
- Modify: `xtask/tests/` (tests, fixtures, golden files)
- Modify: `docs/contributing/add-a-provider.md`, `PROVIDERS.md`

**Interfaces:**
- Consumes: `evidence`, `SectionName`, `effective_status` from Task 1.
- Produces:
  - `pub struct TestList` with `pub fn from_names<I: IntoIterator<Item = String>>(names: I) -> Self`, `pub fn from_cargo(repo_root: &Path) -> Result<Self, TestListError>` and `pub fn has(&self, provider: &str, test: &str) -> bool`, where a name is `<provider>::<module path>::<test>` as Cargo prints it.
  - `pub fn has_live(&self, provider: &str) -> bool`: true when the provider has a test whose final segment starts with `live_`.
  - `check::check(repo_root: &Path, tests: &TestList) -> Vec<Finding>` (the second parameter is new).

`from_cargo` runs `cargo test -p speakmux-providers --lib -- --list --format terse` using the `CARGO` environment variable, falling back to `cargo`, and reads lines of the form `<path>: test`. Ignored tests are listed too.

- [ ] **Step 1: Write failing tests** with `TestList::from_names`, using fixture trees that hold only manifests and the files the evidence rules look for:
  - `done` with the `cap_` test present: no finding; absent: one finding naming the provider, the capability and the test name expected;
  - `partial` needs the `cap_` test in the same way;
  - `unsupported` needs the `unsupported_` test;
  - `planned` with no test: no finding;
  - `unsupported` with a `cap_` test present: a finding; `done` with an `unsupported_` test present: a finding;
  - `recorded_tests` at `partial` with an empty or missing `recordings/` folder: a finding;
  - `live_test` at `partial` with no `live_` test: a finding;
  - `docs_page` at `done` with no `docs/providers/<id>.md`: a finding;
  - `TestList::from_cargo` on a repository root with no `Cargo.toml` returns an error, and `cli::run` turns that into one finding and a non-zero exit (Review Focus 5);
  - parsing of the terse list: a line `groq::tests::cap_stt_sync: test` is found by `has("groq", "cap_stt_sync")`; a line ending `: benchmark` is ignored.
- [ ] **Step 2: Run** `cargo test -p xtask`. Expected: the new tests fail.
- [ ] **Step 3: Implement** `testlist.rs` and the evidence checks. Delete the text search of `tests.rs` and its fixtures.
- [ ] **Step 4: Update the generator.** A side with `unsupported_reason` renders as "Not supported" with the reason in Notes. A model without `live_verified` gets the marker "untested" next to its name. Update the golden files.
- [ ] **Step 5: Rewrite the "What the checker enforces" part of the guide** to match, including the list of what reviewers still check by hand.
- [ ] **Step 6: Run** the full check list from `CONTRIBUTING.md`. Expected: all pass, `cargo xtask check-manifests` prints `0 manifests ok`, `cargo xtask gen-providers --check` exits 0.
- [ ] **Step 7: Commit** `feat(xtask): read capability evidence from the compiled test list`.

### Task 3: Speech types, traits and the error type

**Files:**
- Create: `crates/speakmux-core/src/speech/mod.rs`, `audio.rs`, `stt.rs`, `tts.rs`, `error.rs`, `context.rs`
- Modify: `crates/speakmux-core/src/lib.rs`, `crates/speakmux-core/Cargo.toml`, workspace `Cargo.toml`
- Test: `crates/speakmux-core/tests/speech_error.rs`, `speech_types.rs`

**Interfaces:**
- Produces, all under `speakmux_core::speech`:

```rust
pub enum AudioFormat { Wav, Mp3, Flac, Ogg, Opus, Webm, M4a, Pcm16 { sample_rate: u32 } }
impl AudioFormat {
    pub fn mime(&self) -> &'static str;
    pub fn extension(&self) -> &'static str;
    pub fn from_name(name: &str) -> Option<Self>; // "wav", "mp3", ...; "pcm" is 24000 Hz
}
pub struct AudioInput { pub bytes: Bytes, pub format: AudioFormat }

pub enum SttDetail { Text, Segments, Words }
pub struct SttRequest {
    pub model: String, pub audio: AudioInput,
    pub language: Option<String>, pub prompt: Option<String>, pub detail: SttDetail,
}
pub struct Segment { pub start: f64, pub end: f64, pub text: String }
pub struct Word { pub start: f64, pub end: f64, pub word: String }
pub struct Transcript {
    pub text: String, pub language: Option<String>, pub duration_seconds: Option<f64>,
    pub segments: Vec<Segment>, pub words: Vec<Word>, pub confidence: Option<f32>,
}

pub struct TtsRequest {
    pub model: String, pub input: String, pub voice: String,
    pub language: Option<String>, pub format: AudioFormat, pub speed: Option<f32>,
}
pub struct Speech { pub audio: Bytes, pub format: AudioFormat }
pub struct Voice { pub id: String, pub name: String, pub languages: Vec<String> }

#[async_trait]
pub trait SttProvider: Send + Sync {
    async fn transcribe(&self, request: SttRequest) -> Result<Transcript, ProviderError>;
}
#[async_trait]
pub trait TtsProvider: Send + Sync {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError>;
    async fn voices(&self, model: &str) -> Result<Vec<Voice>, ProviderError>;
}

pub enum ErrorKind {
    Auth, Quota, Timeout, Transport, UnsupportedCapability, UnsupportedLanguage,
    UnsupportedFormat, InputTooLarge, InvalidRequest, InvalidResponse, Upstream,
}
pub struct ProviderError { /* private */ }
impl ProviderError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self;
    pub fn with_status(self, status: u16) -> Self;
    pub fn with_retry_after(self, wait: Duration) -> Self;
    pub fn kind(&self) -> ErrorKind;
    pub fn status(&self) -> Option<u16>;
    pub fn retry_after(&self) -> Option<Duration>;
    pub fn code(&self) -> &'static str;
    pub fn is_retryable(&self) -> bool;
}

pub struct Credential(SecretString);        // Debug prints "Credential(..)"
impl Credential { pub fn new(value: String) -> Self; pub fn expose(&self) -> &str; }
pub struct ProviderContext { pub http: reqwest::Client, pub credential: Credential }
```

`code()` returns the gateway codes of design section 5.1: `provider_auth`, `provider_quota`, `provider_timeout`, `unsupported_language`, `unsupported_format`, `input_too_large`. Three codes are new and are added to that section in this task: `unsupported_capability`, `invalid_request` (for `InvalidRequest`) and `provider_error` (for `Transport`, `InvalidResponse` and `Upstream`).

`is_retryable()` is true for `Quota`, `Timeout`, `Transport` and for `Upstream` with a status of 500 or above. It is false for everything else, so a chain does not retry a request that is wrong.

- [ ] **Step 1: Write failing tests:** the `code()` and `is_retryable()` table above, one assertion per kind; `Upstream` with status 400 is not retryable and with 503 is; `format!("{:?}", Credential::new("secret-value".into()))` does not contain `secret-value`; `AudioFormat::from_name` round-trips with `extension()` for every named format and returns `None` for `"aac"`.
- [ ] **Step 2: Run** `cargo test -p speakmux-core`. Expected: fail.
- [ ] **Step 3: Implement.** Types derive `Debug` and `Clone`; `ProviderError` implements `std::error::Error` through `thiserror`.
- [ ] **Step 4: Add the three codes** to `docs/design.md` section 5.1.
- [ ] **Step 5: Run** fmt, clippy, tests, `cargo doc --no-deps` with warnings denied, `cargo deny check`. Expected: all pass.
- [ ] **Step 6: Commit** `feat(core): speech types, provider traits and the provider error`.

### Task 4: Conformance kit

**Files:**
- Create: `crates/speakmux-core/src/testkit/mod.rs`, `recording.rs`, `replay.rs`, `checks.rs`, `macros.rs`
- Modify: `crates/speakmux-core/Cargo.toml` (feature `testkit`, off by default)
- Test: `crates/speakmux-core/tests/testkit.rs`

**Interfaces:**
- Consumes: Task 3 types.
- Produces, under `speakmux_core::testkit` (feature `testkit`):
  - `pub struct Recording { pub name: String, pub status: u16, pub headers: Vec<(String, String)>, pub body: Bytes }`, stored as `<name>.json` (name, status, headers, `body_file`) next to `<name>.body`.
  - `pub fn load(dir: &Path, name: &str) -> io::Result<Recording>` and `pub fn save(dir: &Path, recording: &Recording) -> io::Result<()>`. `save` drops every header not on the allow-list in Global Constraints.
  - `pub async fn replay(recording: &Recording) -> ReplayServer`, a wiremock server that answers any request with the recording; `ReplayServer::url(&self) -> Url`; `ReplayServer::last_request(&self) -> Option<SeenRequest>` giving method, path, header names and body bytes.
  - One check function per capability in `checks.rs`, named after it: for example `pub async fn stt_sync(provider: &dyn SttProvider, model: &str, audio: AudioInput)`, which panics with a clear message when the capability's contract is broken. Each function's doc comment states the contract.
  - `provider_conformance!`, a macro that a provider's `tests.rs` calls once. For each capability the provider lists under `cap` it generates `#[tokio::test] async fn cap_<section>_<key>()`, which replays the recording `<section>_<key>` from the provider's `recordings/` folder and calls the check. For each under `unsupported` it generates `unsupported_<section>_<key>()`, which asserts the call returns `ErrorKind::UnsupportedCapability` without sending a request.

Contracts the checks enforce:

| Capability | Contract |
| --- | --- |
| `stt.sync` | Non-empty `text`. |
| `stt.language_hint` | The request carried the language; non-empty `text`. |
| `stt.language_detect` | `language` is `Some` when no language was sent. |
| `stt.prompt` | The request carried the prompt. |
| `stt.verbose` | `segments` is non-empty, times do not decrease, `duration_seconds` is `Some`. |
| `stt.word_timestamps` | `words` is non-empty and times do not decrease. |
| `stt.confidence` | `confidence` is `Some` and within 0 to 1. |
| `tts.synthesis` | Non-empty audio. |
| `tts.format_wav` | Audio starts with `RIFF` and holds `WAVE` at byte 8. |
| `tts.format_mp3`, `format_opus`, `format_pcm` | The returned format equals the requested one and the audio is non-empty. |
| `tts.voices` | A non-empty list with unique ids. |
| `tts.speed` | The request carried the speed. |
| `common.error_mapping` | Recordings `error_auth` and `error_bad_request` map to `Auth` and `InvalidRequest`. |
| `common.quota_detection` | Recording `error_quota` maps to `Quota`. |

`stt.max_clip`, `tts.chunking`, `common.multi_credential`, `outbound_proxy`, `passthrough` and `cost_estimate` get their checks in the plans that build those features.

- [ ] **Step 1: Write failing tests:** `save` then `load` round-trips a recording with a binary body; `save` drops an `authorization` and a `set-cookie` header and keeps `retry-after`; `replay` answers with the recorded status, headers and body; each check passes on a hand-built good value and panics on a bad one (use `#[should_panic(expected = "...")]`), covering every row of the table.
- [ ] **Step 2: Run** `cargo test -p speakmux-core --features testkit`. Expected: fail.
- [ ] **Step 3: Implement.** The macro is `macro_rules!`; no procedural macro crate.
- [ ] **Step 4: Run** fmt, clippy with `--all-features`, tests with `--features testkit`, rustdoc. Add `--all-features` to the clippy and test lines in `ci.yml` and `CONTRIBUTING.md`. Expected: all pass.
- [ ] **Step 5: Commit** `feat(core): conformance kit that replays recorded provider responses`.

### Task 5: The OpenAI-compatible adapter

**Files:**
- Create: `crates/speakmux-providers/src/openai_compatible/mod.rs`, `stt.rs`, `tts.rs`, `error.rs`, `provider.toml`, `tests.rs`
- Create: `docs/providers/openai_compatible.md`
- Modify: `crates/speakmux-providers/src/lib.rs`, `crates/speakmux-providers/Cargo.toml`, `PROVIDERS.md`

**Interfaces:**
- Consumes: Task 3 types; Task 4 `replay` for unit tests.
- Produces:

```rust
pub struct OpenAiCompatible { /* private */ }
impl OpenAiCompatible {
    /// `base_url` ends before `/audio`, for example `https://api.groq.com/openai/v1`.
    pub fn new(base_url: Url, context: ProviderContext, voices: Vec<Voice>) -> Self;
}
impl SttProvider for OpenAiCompatible { .. }
impl TtsProvider for OpenAiCompatible { .. }
```

Request mapping:

- `transcribe` sends `POST {base_url}/audio/transcriptions` as multipart with `file` (file name `audio.<extension>`, the format's MIME type), `model`, and `language` and `prompt` when set. `SttDetail::Text` sends `response_format=json`; `Segments` sends `verbose_json`; `Words` sends `verbose_json` and `timestamp_granularities[]=word` and `timestamp_granularities[]=segment`.
- `synthesize` sends `POST {base_url}/audio/speech` as JSON with `model`, `input`, `voice`, `response_format` (the format's name; `Pcm16` is `pcm`), and `speed` only when set.
- `voices` returns the list given to `new`; the OpenAI format has no voices endpoint.
- Both send `Authorization: Bearer <credential>`.

Error mapping, by status: 401 and 403 are `Auth`; 402 and 429 are `Quota`, with `retry_after` read from the `retry-after` header when it is a whole number of seconds; 413 is `InputTooLarge`; 400, 404 and 422 are `InvalidRequest`; every other non-success status is `Upstream`. The message is the `error.message` field when the body is JSON of that shape, otherwise `HTTP <status>`. A reqwest timeout is `Timeout`; any other send failure is `Transport`, with a message built from the error's kind, not its `Display`, so no URL or header is included.

- [ ] **Step 1: Write failing unit tests** in `tests.rs` with hand-written responses served by `replay`:
  - `transcribe` with each `SttDetail` sends the fields listed above (assert on `last_request`) and parses `text`, `language`, `duration`, `segments` and `words`;
  - `synthesize` sends the JSON fields above, omits `speed` when unset, and returns the body bytes;
  - each row of the error mapping, one test per status;
  - Review Focus 1 to 4, one test each. For the timeout, build the client with a 50 ms timeout against a server that delays 500 ms; for the connection failure, use a closed port;
  - an error whose message would contain the credential (serve a body that echoes it) is returned with the credential replaced by `[redacted]`.
- [ ] **Step 2: Run** `cargo test -p speakmux-providers`. Expected: fail.
- [ ] **Step 3: Implement.** Declare `pub mod openai_compatible;` in `lib.rs`.
- [ ] **Step 4: Write the manifest.** Every capability is `planned` with the note "Verified through the vendors that use this adapter; no self-hosted server has been tested." `docs_page` is `done`. Both sides list one model, `id = "configured-by-user"`, group `free`, without `live_verified`.
- [ ] **Step 5: Write the documentation page:** what the adapter is for, the base URL rule, and that statuses for a named vendor are on that vendor's page.
- [ ] **Step 6: Run** the full check list, then `cargo xtask gen-providers`. Expected: all pass; `PROVIDERS.md` gains the row.
- [ ] **Step 7: Commit** `feat(providers): OpenAI-compatible speech adapter`.

### Task 6: Groq

**Files:**
- Create: `crates/speakmux-providers/src/groq/mod.rs`, `provider.toml`, `tests.rs`, `live.rs`, `recordings/`
- Create: `docs/providers/groq.md`, `testdata/audio/README.md`, `testdata/audio/en-hello.wav`
- Modify: `crates/speakmux-providers/src/lib.rs`, `PROVIDERS.md`, `.gitattributes` (mark `*.body` and `*.wav` binary)

**Interfaces:**
- Consumes: `OpenAiCompatible`, the conformance kit.
- Produces: `pub const BASE_URL: &str = "https://api.groq.com/openai/v1";` and `pub fn provider(context: ProviderContext) -> OpenAiCompatible`.

What Groq's documentation said on 2026-12-11, to confirm live:

- Speech-to-text models `whisper-large-v3` and `whisper-large-v3-turbo`; upload limit 25 MB on the free tier; input formats flac, mp3, mp4, mpeg, mpga, m4a, ogg, wav, webm; response formats json, text, verbose_json; word and segment timestamps.
- Text-to-speech models `canopylabs/orpheus-v1-english` and `canopylabs/orpheus-arabic-saudi`; input limited to 200 characters; WAV output only. The API reference page lists more formats and a `speed` field; the model page does not. Trust the live result.
- Errors are `{"error": {"message": ..., "type": ...}}`; a 429 carries `retry-after` in seconds.

The test clip `testdata/audio/en-hello.wav` is supplied by the owner: a few seconds of their own speech, 16 kHz mono WAV, released under the repository licence. `testdata/audio/README.md` records who recorded each clip, the words spoken and the licence. Do not use a clip from any other source.

- [ ] **Step 1: Write `live.rs`:** ignored tests named `live_<section>_<key>`, one per capability in the table below. Each builds the provider with the key from `GROQ_API_KEY`, makes the real call, runs the same check function the conformance test uses, and, when `SPEAKMUX_RECORD=1`, saves the response as the recording `<section>_<key>`. For the error recordings, call with a wrong key (`error_auth`) and with a model that does not exist (`error_bad_request`). Do not provoke a real 429: build `error_quota` from Groq's documented 429 shape and say so in its `name` field and in the manifest note.
- [ ] **Step 2: Run the live tests** with recording on: `cargo test -p speakmux-providers --lib groq::live -- --ignored`. Expected: pass, and `recordings/` is filled. Open each recording and confirm no key, account id or email is in it.
- [ ] **Step 3: Write `tests.rs`** with one `provider_conformance!` call listing the capabilities in the table.
- [ ] **Step 4: Run** `cargo test -p speakmux-providers`. Expected: pass, offline.
- [ ] **Step 5: Write the manifest** from the live results:

| Capability | Status at the end of this plan |
| --- | --- |
| `stt.sync`, `language_hint`, `language_detect`, `prompt`, `verbose`, `word_timestamps` | `partial`: "Recorded and live checks pass; awaiting the end-to-end run." |
| `stt.confidence` | `planned`: decided with the language retry in plan 2b. |
| `stt.max_clip` | `planned`: plan 2b. |
| `tts.synthesis`, `voices`, `format_wav` | `partial`, same note. |
| `tts.speed`, `format_mp3`, `format_opus`, `format_pcm` | `unsupported` if the live call rejects them, with the provider's message in the note; otherwise `partial`. |
| `tts.chunking` | `planned`: plan 2b. |
| `common.error_mapping`, `quota_detection`, `recorded_tests`, `live_test` | `partial`. The `quota_detection` note says its recording is built from the documented shape. |
| `common.docs_page` | `done`. |
| `common.multi_credential`, `outbound_proxy`, `passthrough`, `cost_estimate` | `planned`. |

  Models: the two speech-to-text and two text-to-speech models, group `free`, each with `live_verified` set only if it was called in Step 2. Prices and limits come from Groq's pricing page, read on the day, with `as_of`.
- [ ] **Step 6: Write `docs/providers/groq.md`:** how to get a key, the models, the 200-character speech limit, what is not supported, and the date of the last live run.
- [ ] **Step 7: Run** the full check list and `cargo xtask gen-providers`. Expected: all pass, `cargo xtask check-manifests` prints `2 manifests ok`.
- [ ] **Step 8: Commit** `feat(providers): Groq, verified against recorded and live responses`.

### Task 7: Contributor documents

**Files:**
- Modify: `docs/contributing/add-a-provider.md`, `crates/speakmux-providers/template/README.md`, `CONTRIBUTING.md`, `CHANGELOG.md`, `README.md`

- [ ] **Step 1: Rewrite the guide** around the real steps a contributor now takes: copy the template, write the manifest, write the adapter or reuse `openai_compatible`, write `live.rs`, record, call `provider_conformance!`, write the documentation page. Use Groq as the worked example. State that a contributor needs their own provider account, and that a maintainer re-runs the live tests before any capability becomes `done`.
- [ ] **Step 2: Update** `CONTRIBUTING.md` (how to run live tests, the recording rules from Global Constraints), `CHANGELOG.md` and the status section of `README.md`.
- [ ] **Step 3: Run** the full check list. Expected: all pass.
- [ ] **Step 4: Commit** `docs: contributor guide for the provider interface`.
