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

3. Delete the `[stt.capabilities]` or `[tts.capabilities]` section if the
   provider does not offer that side. Keep at least one of the two. Keep
   `[common.capabilities]`.

4. Leave every status as `planned`. Until the provider has an adapter
   (milestone 2), `done` and `unsupported` cannot be recorded honestly: both
   need a test function in the provider's `tests.rs`, and nothing compiles or
   runs that file before adapters exist. Write what you know in the note
   instead, for example `"provider has no word timestamps; will be
   unsupported"` or `"supported by the provider's /v1/listen endpoint"`.

5. Replace the two placeholder `[[models]]` blocks at the bottom of the
   template with the provider's real models, one block for each model. Each
   section you kept needs at least one model of its kind, and a model's `kind`
   must match a section you kept. Leave out a limit you do not know rather
   than setting it to 0.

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

A manifest lists every capability of each section it keeps. A missing key, or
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
| `unsupported` | The provider cannot do it, and we do not plan to emulate it. | A `note` that says why. No `live_verified`. A test function `unsupported_<section>_<key>`. |
| `done` | Built, and proven against the real provider. | A `live_verified` date. A test function `cap_<section>_<key>`. |

`<section>` is `stt`, `tts` or `common`, and `<key>` is the capability key.
For example, `done` on `stt.sync` needs a function named `cap_stt_sync`, and
`unsupported` on `tts.format_opus` needs `unsupported_tts_format_opus`. Put
these functions in a `tests.rs` file next to the manifest.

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

### What the checker enforces today

`cargo xtask check-manifests` enforces:

- The manifest parses, has `schema = 1`, and has no unknown keys.
- `id` is a snake_case Rust identifier and equals the folder name, and no two
  providers share an id.
- `name` is not blank (`EmptyName`). `homepage`, `docs` and `terms` start with
  `http://` or `https://` (`InvalidUrl`). `tracking_issue`, when set, is not 0
  (`InvalidTrackingIssue`).
- Every capability key of each kept section is present, and none is unknown.
- `partial`, `planned` and `unsupported` have a non-empty note.
- `done` has a `live_verified` date. `planned` and `unsupported` do not.
- A model's kind has a matching section, a model is not listed twice, and its
  price unit fits its kind (audio hours for STT, million characters for TTS).
- Each `stt` or `tts` section that is present has at least one model of that
  kind (`SectionWithoutModel`).
- A price amount is a finite number of zero or more (`InvalidPrice`).
- A model's `max_clip_seconds`, `max_bytes` and `max_chars`, when set, are not
  0 (`InvalidLimit`).
- For every `done` and `unsupported` capability, `tests.rs` contains a
  function with the required name.
- A provider folder without a `provider.toml` is reported.

The checker does not yet enforce the following. Reviewers check them by hand
until the adapter work in milestone 2 lands:

- That a provider folder has an adapter. Adapters do not exist yet.
- That the named test functions pass, or that they test the right thing. The
  checker only looks for the function name. Once adapters are compiled,
  `cargo test` runs them.
- That `live_verified` is truthful. It is a claim, backed by the smoke and
  end-to-end runs above.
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
