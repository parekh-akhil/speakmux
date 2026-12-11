# Add a provider

This guide shows how to add a speech provider to speakmux, and how a provider
is tracked from `planned` to `done`.

## What you can do today

Every provider is described by a manifest file, `provider.toml`. A script
checks the manifest, and `PROVIDERS.md` is generated from it.

The Rust adapter template and the recorded-response test harness arrive in
milestone 2, because the provider traits do not exist yet. Until then you can
add a new manifest or correct an existing one. You cannot add an adapter.

A manifest on its own is useful. It records what a provider offers, which
capabilities we plan to build, and links to its documentation.

## Before you start

You need Rust, installed with [rustup](https://rustup.rs). `rust-toolchain.toml`
selects the latest stable release, so `cargo` picks it up on its own. The
minimum supported Rust version is 1.100, and CI tests both.

Pick an `id` for the provider. It is a snake_case Rust identifier, because the
provider's folder is also a Rust module: start with a lowercase ASCII letter,
then use only lowercase ASCII letters, digits and `_`, for example
`my_provider` or `openai_compatible`. A `-` is not allowed. The folder name and
the `id` must be the same.

## Steps

1. Copy the template folder:

   ```sh
   cp -r crates/speakmux-providers/template crates/speakmux-providers/src/my_provider
   rm crates/speakmux-providers/src/my_provider/README.md
   ```

2. Open `crates/speakmux-providers/src/my_provider/provider.toml`. Set `id`,
   `name`, `homepage`, `docs`, `terms` and `auth`. Use the provider's real
   pages.

3. If the provider does not offer one side, replace that side's
   `[stt.capabilities]` or `[tts.capabilities]` table with a reason, for
   example `[tts]` followed by `unsupported_reason = "The free tier has no
   text-to-speech."`, and remove that side's models. A manifest needs both
   `[stt]` and `[tts]`, each filled in or carrying a reason. Keep
   `[common.capabilities]`.

4. Leave every status as `planned`. Until the provider has an adapter
   (milestone 2), `done`, `partial` and `unsupported` cannot be recorded
   honestly: they need a test in the provider's module that Cargo compiles and
   lists, and nothing compiles one before adapters exist. Write what you know
   in the note instead, for example `"provider has no word timestamps; will be
   unsupported"` or `"supported by the provider's /v1/listen endpoint"`.

5. Replace the two placeholder `[[models]]` blocks at the bottom of the
   template with the provider's real models, one block for each model. Each
   section you filled in needs at least one model of its kind, and a model's
   `kind` must match a section you filled in. Leave out a limit you do not
   know rather than setting it to 0.

6. Run the checks:

   ```sh
   cargo xtask check-manifests
   cargo xtask gen-providers
   cargo xtask gen-providers --check
   ```

   `check-manifests` prints `N manifests ok` when everything passes, or lists
   each problem with the provider and the file. `gen-providers` rewrites
   `PROVIDERS.md` from the manifests, and `gen-providers --check` fails if the
   committed file is out of date. Commit the regenerated `PROVIDERS.md` with
   your manifest.

7. Open a pull request. Each provider also gets one GitHub tracking issue for
   discussion. When it exists, set `tracking_issue` to its number.

## Capabilities

A manifest lists every capability of each section it fills in. A missing key, or
a key that is not in the lists below, is an error.

### Speech to text (`[stt.capabilities]`)

| Key | What it means |
| --- | --- |
| `sync` | Transcribe one short audio clip in a single request and return the text. |
| `language_hint` | Let the caller name the spoken language to improve accuracy. |
| `language_detect` | Detect the spoken language automatically and report it. |
| `prompt` | Accept a prompt or keyword list that biases the transcript. |
| `word_timestamps` | Return a start and end time for each word. |
| `verbose` | Return the OpenAI `verbose_json` response shape: segments, and word timestamps where supported. |
| `confidence` | Return a confidence score for the transcript. |
| `max_clip` | Respect the longest clip and largest file the provider accepts, and report a clear error when exceeded. |

### Text to speech (`[tts.capabilities]`)

| Key | What it means |
| --- | --- |
| `synthesis` | Turn text into speech audio in a single request. |
| `voices` | List the voices the provider offers and let the caller pick one. |
| `speed` | Let the caller change the speaking speed. |
| `format_wav` | Produce WAV audio. |
| `format_pcm` | Produce raw PCM audio. |
| `format_mp3` | Produce MP3 audio. |
| `format_opus` | Produce Opus audio. |
| `chunking` | Split text longer than the provider limit into pieces and join the audio. |

### Common (`[common.capabilities]`)

| Key | What it means |
| --- | --- |
| `error_mapping` | Turn provider errors into the gateway's typed errors. |
| `quota_detection` | Recognise rate-limit and quota-exhausted responses so the gateway can fall back. |
| `multi_credential` | Hold several credentials for this provider, and fail over to the next one on an authentication or quota error. |
| `outbound_proxy` | Send requests through a configured outbound proxy. |
| `passthrough` | The gateway forwards `/passthrough/{provider}/...` to the provider's native API unchanged, using the stored credential. |
| `cost_estimate` | Estimate the cost of a request from the model's published price. |
| `recorded_tests` | Run the shared conformance suite against recorded provider responses, with no key. |
| `live_test` | Provide a live test, run by maintainers with a real key before a release. |
| `docs_page` | Have a documentation page for this provider. |

## Statuses

Each capability has a `status`. Here is what each one means and what it
requires. Until the provider has an adapter (milestone 2), keep every status
`planned` and put what you know in the note, as step 4 says.

| Status | Meaning | Needs |
| --- | --- | --- |
| `planned` | Not built yet, but intended. | A `note`. No `live_verified`. |
| `partial` | Built with known gaps, or covered only by recorded-response tests. | A `note` that says what is missing. |
| `unsupported` | The provider cannot do it, and we do not plan to emulate it. | A `note` that says why. No `live_verified`. A compiled test `unsupported_<section>_<key>`. |
| `done` | Built, and proven against the real provider. | A `live_verified` date. A compiled test `cap_<section>_<key>`. |

`<section>` is `stt`, `tts` or `common`, and `<key>` is the capability key.
For example, `done` or `partial` on `stt.sync` needs a test named
`cap_stt_sync`, and `unsupported` on `tts.format_opus` needs
`unsupported_tts_format_opus`. The tests live in the provider's module, and the
checker finds them in the list of compiled tests, as the next section
describes. Three common capabilities are proven another way: `recorded_tests`
by a file in the provider's `recordings/` folder, `live_test` by a test named
`live_...`, and `docs_page` by the page `docs/providers/<id>.md`.

Dates are quoted strings in `YYYY-MM-DD` form:

```toml
sync = { status = "done", live_verified = "2026-12-20" }
prompt = { status = "unsupported", note = "the provider has no prompt parameter" }
```

### When a capability is `done`

A capability moves to `done` only after both of these pass against the real
provider:

1. A smoke test: one live call for the capability through the adapter.
2. An end-to-end test: the same call through the running gateway, covering the
   public API, the chain, the usage log and the playground.

Passing recorded-response tests alone leaves the capability at `partial`.
Set `live_verified` to the date of the last passing live run, and update it
when you run the live tests again.

### What the checker enforces

`cargo xtask check-manifests` first checks each manifest on its own, then asks
Cargo for the list of tests compiled into `speakmux-providers` and compares it
with what the manifests claim.

The manifest rules:

- The manifest parses, has `schema = 1`, and has no unknown keys.
- `id` is a snake_case Rust identifier and equals the folder name, and no two
  providers share an id.
- `name` is not blank (`EmptyName`). `homepage`, `docs` and `terms` start with
  `http://` or `https://` (`InvalidUrl`). `tracking_issue`, when set, is not 0
  (`InvalidTrackingIssue`).
- Both `[stt]` and `[tts]` are present, each either filled in or carrying an
  `unsupported_reason` (`MissingSection`). A section with a reason lists no
  capabilities and no models of its kind, and its reason is not blank
  (`ReasonWithContent`). `[common]` is always filled in.
- Every capability key of each filled-in section is present, and none is
  unknown.
- `partial`, `planned` and `unsupported` have a non-empty note.
- `done` has a `live_verified` date, except for `recorded_tests` and
  `docs_page`. `planned` and `unsupported` do not have one.
- A model's kind has a matching section, a model is not listed twice, and its
  price unit fits its kind (audio hours for STT, million characters for TTS).
- Each filled-in `stt` or `tts` section has at least one model of that kind
  (`SectionWithoutModel`).
- A model's capability override names a capability of its kind, is never
  `done`, and has a note.
- A price amount is a finite number of zero or more (`InvalidPrice`).
- A model's `max_clip_seconds`, `max_bytes` and `max_chars`, when set, are not
  0 (`InvalidLimit`).
- A provider folder without a `provider.toml` is reported.

The evidence rules, for the provider's own capabilities. A test name is
matched on its first path segment (the provider) and its last (the test), so
`groq::tests::cap_stt_sync` and `groq::live::live_stt_sync` both belong to
`groq`:

| Capability | `done` and `partial` need | `unsupported` needs | `planned` needs |
| --- | --- | --- | --- |
| Every `stt` and `tts` key, and the `common` keys other than the three below | A compiled test named `cap_<section>_<key>`, and no test named `unsupported_<section>_<key>` | A compiled test named `unsupported_<section>_<key>`, and no test named `cap_<section>_<key>` | Nothing |
| `recorded_tests` | At least one file in `crates/speakmux-providers/src/<id>/recordings/` | Nothing | Nothing |
| `live_test` | A compiled test whose name starts with `live_` | Nothing | Nothing |
| `docs_page` | The file `docs/providers/<id>.md` | Nothing | Nothing |

A test is in the list only if its module is declared and compiles. A
commented-out test, or a file the crate never compiles, is no evidence. If
Cargo cannot produce the list, for example because `speakmux-providers` does
not build, the checker reports that as a single finding and does not report
each capability as missing. A recordings folder or a documentation page that
cannot be read because of an I/O error is a finding too, never a pass. When
there are no providers, the checker does not run Cargo.

`cargo xtask gen-providers` reads the manifests only. It does not ask Cargo
for the test list.

Reviewers still check these by hand:

- That a named test tests the right thing. The checker finds the name; `cargo
  test` runs the test, and review reads it.
- That a recording is a real, scrubbed provider response, and that the
  recordings cover the capability.
- That `live_verified` is truthful. It is a claim, backed by the smoke and
  end-to-end runs above. The same holds for a model's own `live_verified`
  date, which `PROVIDERS.md` uses to mark a model as untested when it is
  missing.
- That a capability marked `done` for the provider holds for every model that
  does not override it.
- That a documentation page says something useful.
- The release bar below.

## The release bar for v1

For an adapter to ship in v1, these capabilities must be `done`:

- Speech to text: `sync`, `language_hint`, `max_clip`.
- Text to speech: `synthesis`, `voices`, `format_wav`, `chunking`.
- Common: `error_mapping`, `quota_detection`, `outbound_proxy`,
  `cost_estimate`, `recorded_tests`, `live_test`, `docs_page`.

Everything else can be `planned` or `unsupported`.

If a provider cannot meet the bar for one side, for example it has no free
tier for speech to text or has retired a model, that side ships as
`unsupported` with the reason in the note. Alternatively the adapter moves to
the next release. Neither blocks v1.

## Recordings

The shared conformance suite runs every adapter against recorded provider
responses, so tests need no key. Recordings are scrubbed of secrets. The
folder layout for recordings, and the harness that replays them, are added in
milestone 2. This guide will be updated then.

## Check your work

Run these from the repository root before you open a pull request:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
cargo xtask check-manifests
cargo xtask gen-providers --check
cargo deny check
```

`cargo deny` is installed with `cargo install cargo-deny --locked`. The same
list, and the checks for `web/`, are in [CONTRIBUTING.md](../../CONTRIBUTING.md).
