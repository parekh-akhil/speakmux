# Add a provider

This guide shows how to add a speech provider to speakmux: the manifest, the
code, the tests, the recorded answers and the documentation page. It also
says what each capability status requires.

[Groq](../providers/groq.md) is the worked example of a provider built on the
OpenAI-compatible adapter. Its files are in
`crates/speakmux-providers/src/groq/`. Read them next to this guide.
[Deepgram](../providers/deepgram.md), in
`crates/speakmux-providers/src/deepgram/`, is the example of a provider with a
wire format and code of its own.

## What exists today

- The provider interface in `speakmux-core`: the speech request and response
  types, the traits `SttProvider` and `TtsProvider`, and one error type,
  `ProviderError`.
- A conformance kit in `speakmux-core`, behind the `testkit` feature. It
  replays recorded provider answers and checks each capability.
- `openai_compatible`, an adapter for servers that use the OpenAI audio
  format.
- Groq, built on that adapter, for both directions, and OpenAI for speech to text.
- Deepgram, Gemini and Gnani, with adapters of their own, for both directions.
  They also stream speech while it is made and transcribe live, over a WebSocket.
- Sarvam, with an adapter of its own for both directions, which streams speech.
  It has not been tried with Sarvam itself yet.
- `speakmux-local`, the models that run on this computer. It is no provider in
  the cloud, so this guide does not cover it: see
  [docs/providers/local.md](../providers/local.md).
- [PROVIDERS.md](../../PROVIDERS.md), with what each of them can do and what is
  still missing. It is made from the manifests.
- The configuration file, the registry that builds providers from it, and the
  chains that route a request. See
  [docs/configuration.md](../configuration.md) and
  [docs/routing.md](../routing.md).
- The gateway, `speakmux serve`, with its public API. See
  [docs/api.md](../api.md). It checks a request against the limits in a
  provider's manifest before the provider is called, and it splits text that is
  longer than a model accepts.
- The web page, with the Speak and Listen playgrounds and the usage log. See
  [docs/dashboard.md](../dashboard.md).

A provider in the registry can be run through the gateway. The best status you
set yourself is `partial`; a maintainer sets `done`. See
[Statuses](#statuses).

## Before you start

You need:

- **Rust.** [CONTRIBUTING.md](../../CONTRIBUTING.md) says how to set up.
- **Your own account with the provider, and an API key.** The live tests call
  the real provider with your key. The project does not share keys. Never
  commit a key, and never paste one into an issue or a pull request.
- **An `id` for the provider.** It is a snake_case Rust identifier, because
  the provider's folder is also a Rust module. Start with a lowercase ASCII
  letter, then use only lowercase ASCII letters, digits and `_`, for example
  `my_provider` or `openai_compatible`. A `-` is not allowed. The folder name
  and the `id` must be the same.

Before you write code, read the provider's API documentation and its terms.
Check that the terms allow this use.

## The files of a provider

```
crates/speakmux-providers/src/my_provider/
  provider.toml   the manifest: capabilities, statuses, models, prices
  mod.rs          the code that builds the provider
  tests.rs        the test cases and the provider_conformance! call
  live.rs         the live tests, ignored by default
  recordings/     recorded answers: <name>.json and <name>.body
docs/providers/my_provider.md   the documentation page
```

Groq has the same files. It also has `tests/recorded.rs`, with extra tests of
its recorded answers.

## Steps

### 1. Copy the template

```sh
cp -r crates/speakmux-providers/template crates/speakmux-providers/src/my_provider
rm crates/speakmux-providers/src/my_provider/README.md
```

### 2. Write the manifest

Open `crates/speakmux-providers/src/my_provider/provider.toml`.

1. Set `id`, `name`, `homepage`, `docs`, `terms` and `auth`. Use the
   provider's real pages. `auth` says how the key is sent: `bearer` for
   `Authorization: Bearer <key>`, `token` for `Authorization: Token <key>`,
   `header-key` for a header of the provider's own, or `none`, `basic`,
   `signed` or `token-exchange`.
2. Leave every status as `planned` for now. You change a status in step 9,
   when its test exists.
3. If the provider does not offer one side, replace that side's
   `[stt.capabilities]` or `[tts.capabilities]` table with a reason, and
   remove that side's models:

   ```toml
   [tts]
   unsupported_reason = "The provider has no text to speech."
   ```

   A manifest needs both `[stt]` and `[tts]`, each filled in or carrying a
   reason. Keep `[common.capabilities]`.
4. Replace the placeholder `[[models]]` blocks with the provider's real
   models, one block for each model. Each side you filled in needs at least
   one model of its kind. Leave out a limit you do not know. Do not set it to
   0.
5. Take prices and limits from the provider's own pages, set a price's `as_of`
   to the day you read it and its `source` to the page's address. The web
   page's Usage estimates costs from these prices. The gateway enforces the limits: it refuses a
   request over `max_bytes`, `max_clip_seconds`, `input_formats` or
   `output_formats` before the provider is called, and splits or refuses text
   over `max_chars`. A limit that is too low refuses requests the provider
   would serve.

In a note, say where a fact comes from. Write "The provider's documentation
says ..." for a fact you read, and "Observed on 2026-12-11: ..." for a fact
you saw in an answer. Do not write a fact from documentation as if you had
tested it. Groq's manifest shows both forms.

### 3. Write the code

There are two cases.

**The provider uses the OpenAI audio format.** Reuse the adapter in
`crates/speakmux-providers/src/openai_compatible/`. The provider's `mod.rs`
is then short. This is the pattern of `groq/mod.rs`:

```rust
//! My Provider: speech to text in the OpenAI audio format.

#[cfg(test)]
mod live;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use speakmux_core::speech::{ErrorKind, ProviderContext, ProviderError};
use url::Url;

use crate::openai_compatible::{Capability, OpenAiCompatible, VendorOptions};

/// The base URL of My Provider's OpenAI-compatible API.
pub const BASE_URL: &str = "https://api.example.com/v1";

/// Builds the provider that talks to My Provider at [`BASE_URL`].
///
/// # Errors
///
/// Returns an [`ErrorKind::InvalidRequest`] error when [`BASE_URL`] cannot be
/// read as a URL.
pub fn provider(context: ProviderContext) -> Result<OpenAiCompatible, ProviderError> {
    let base_url = Url::parse(BASE_URL)
        .map_err(|_| ProviderError::new(ErrorKind::InvalidRequest, "the base URL is not a URL"))?;
    Ok(provider_at(base_url, context))
}

/// Builds the provider for another base URL: a local server that replays
/// recorded answers, or one that passes requests on to the real provider.
pub fn provider_at(base_url: Url, context: ProviderContext) -> OpenAiCompatible {
    OpenAiCompatible::new(base_url, context, options())
}

/// How My Provider differs from the full OpenAI audio format.
fn options() -> VendorOptions {
    VendorOptions {
        unsupported: BTreeSet::from([Capability::Prompt]),
        ..VendorOptions::default()
    }
}
```

Three things to know:

- `provider(context)` returns a `Result`. Code outside tests may not panic,
  so a base URL that cannot be parsed is returned as an error.
- `provider_at(base_url, context)` exists for the tests. A recorded test
  gives it the address of a local replay server. A live test gives it the
  address of a local capture server.
- `VendorOptions` says how the provider differs from the full format. It has
  four fields:

  | Field | What it holds |
  | --- | --- |
  | `voices` | The voices of each model, keyed by the model's id. `voices(model)` returns the list of that model, and an empty list for a model that is not a key. The OpenAI format has no endpoint that lists voices, so the lists are fixed in code. |
  | `unsupported` | The capabilities the provider does not offer, or accepts and ignores. The adapter refuses a request that needs one of them with an `UnsupportedCapability` error. It refuses locally: nothing is sent to the provider. A speaking speed of exactly 1.0 is the one exception: it is sent without the `speed` field. |
  | `pcm_sample_rate` | The sample rate of the PCM audio the provider returns. The default is 24000. A request for PCM at another rate is refused locally with an `UnsupportedFormat` error. |
  | `language_as_list` | Whether the language hint is sent as a list of one, the form field `languages[]`, in place of `language`. The default is `false`. OpenAI's `gpt-transcribe` is the one that needs it. |

  `VendorOptions::default()` supports everything and has no voices. List a
  capability as unsupported only when you have seen the provider reject it,
  when you have seen it accept the parameter and ignore it, or when its
  documentation says clearly that it does not offer it.

**The provider has its own wire format.** Write the adapter in the provider's
folder. Implement the traits from `speakmux_core::speech`:

```rust
#[async_trait]
pub trait SttProvider: Send + Sync {
    async fn transcribe(&self, request: SttRequest) -> Result<Transcript, ProviderError>;
}

#[async_trait]
pub trait TtsProvider: Send + Sync {
    async fn synthesize(&self, request: TtsRequest) -> Result<Speech, ProviderError>;
    async fn voices(&self, model: &str) -> Result<Vec<Voice>, ProviderError>;
}
```

For a provider with its own wire format, use the `deepgram` folder as the
example: `stt.rs` and `tts.rs` build the requests, `transcript.rs` reads the
answers, `voices.rs` holds a fixed voice list and `error.rs` maps the statuses
to error kinds. `gemini` is a second example, with the audio as base64 in
JSON. Keep these rules:

- `voices(model)` returns an empty list when the provider has no voice list
  for the model. Return an error only when the lookup itself fails, for
  example when the voices come from an API call and the call is rejected.

- Provide `provider(context)` and `provider_at(base_url, context)`, as above,
  so the same tests work.
- Build the HTTP client with `speakmux_core::speech::http_client()`, not with
  `reqwest::Client::new()`.
- Return a `ProviderError` with the right `ErrorKind` for every failure. Do
  not panic.
- Never put the credential, a full URL or a response body in an error
  message.
- Use the shared pieces in `crates/speakmux-providers/src/upstream.rs`, as
  the OpenAI-compatible adapter does: `header_value` builds the header that
  carries the key and refuses a key that cannot be sent, `from_send` turns a
  failed send into a `Timeout` or `Transport` error that names no URL,
  `retry_after` reads the wait of a `retry-after` header, and `redact` takes
  the key out of a provider's message. For a provider that sends speech
  while it makes it, `spoken.rs` beside it gives the audio of an answer as it
  arrives: `BodyAudio` when the body is the audio, and `EventAudio` when the
  audio is in server-sent events, with an `EventReader` for the provider's
  events. Shared code lives in files, not
  folders, under `src/`, because every folder there is a provider to the
  manifest checker.
- For a provider that takes terms to listen for in place of a free-text
  prompt, read the prompt with `key_terms::of` in
  `crates/speakmux-providers/src/key_terms.rs`, as Deepgram and Gemini do. It
  splits the prompt at commas and line ends, so every such provider reads a
  prompt the same way.
- Refuse a capability the provider does not have with
  `ErrorKind::UnsupportedCapability`, before any request is sent.

In both cases, declare the module in `crates/speakmux-providers/src/lib.rs`:

```rust
pub mod my_provider;
```

A folder that is not declared there is not compiled, and its tests are no
evidence.

Then add the provider to the registry, so that a configuration file can name
it: one entry in `TABLE` in `crates/speakmux-providers/src/registry.rs`, with
the provider's id as the kind, the sides it serves and the function that
builds it. A test fails for a provider folder without a kind.
[CONTRIBUTING.md](../../CONTRIBUTING.md#routing-code) says more.

### 4. Choose the test audio

Speech-to-text tests send a clip from `testdata/audio/`. Use an existing clip
when one fits. [testdata/audio/README.md](../../testdata/audio/README.md)
lists the clips and the words spoken in each.

To add a clip:

- Record your own voice, or use audio that you have the right to release
  under Apache-2.0.
- Do not add speech that a vendor's engine synthesised.
- Say nothing personal in a clip.
- Convert it to 16 kHz, mono, 16-bit WAV. Keep it under 15 seconds.
- Add a row to the table in that README with the exact words spoken.

### 5. Write the test cases

`tests.rs` holds the cases that the recorded tests and the live tests share,
so both send the same request. A case is an `SttCase` (a model, a clip and
its language) or a `TtsCase` (a model, a voice, a text and a format). Both
are in `speakmux_core::testkit`. A `TtsCase` also holds the sample rate the
`tts.format_pcm` tests ask for, `pcm_sample_rate`. It is 24000 unless you
set it; set it to the `pcm_sample_rate` of your `VendorOptions` when that
differs.

```rust
//! My Provider's conformance tests, replayed from the answers in
//! `recordings/`, and the case they share with the live tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};

use bytes::Bytes;
use speakmux_core::speech::{AudioFormat, AudioInput};
use speakmux_core::testkit::SttCase;

/// The folder of the recordings.
pub(super) fn recordings() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/my_provider/recordings")
}

/// A short English clip from `testdata/audio/` at the repository root.
pub(super) fn short_case() -> SttCase {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/audio/en-weather.wav");
    let audio = AudioInput {
        bytes: Bytes::from(fs::read(path).unwrap()),
        format: AudioFormat::Wav,
    };
    SttCase::new("example-stt-1", audio, "en")
}
```

You add the `provider_conformance!` call to this file in step 8.

### 6. Write the live tests

`live.rs` makes the same calls against the real provider. The rules:

- A live test is named `live_<section>_<key>`, for example `live_stt_sync`.
- It is marked `#[ignore]`, so `cargo test` and CI never run it.
- It reads the key from an environment variable, for example
  `MY_PROVIDER_API_KEY`, and fails with a clear message when the variable is
  not set. It checks the key before it makes any call or writes any file.
- It runs the same check function as the recorded test, from
  `speakmux_core::testkit::checks`.
- It sends its requests through a capture server.

The capture server is a local server from `speakmux_core::testkit::capture`.
It passes each request on to the real provider, hands the answer back
unchanged, and keeps the last answer. The test saves that answer as a
recording, so the recording holds the same bytes that the adapter read. The
capture server keeps nothing of a request: not its headers, so not the key,
and not its body.

```rust
//! Live tests: the calls of the conformance tests, made against My Provider
//! itself. They are ignored by default and need a key in
//! `MY_PROVIDER_API_KEY`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::env;

use speakmux_core::speech::{Credential, ProviderContext, http_client};
use speakmux_core::testkit::{capture, checks, save};
use url::Url;

use super::tests::{recordings, short_case};
use super::{BASE_URL, provider_at};

#[tokio::test]
#[ignore = "calls My Provider"]
async fn live_stt_sync() {
    let key = env::var("MY_PROVIDER_API_KEY").unwrap_or_default();
    assert!(!key.trim().is_empty(), "MY_PROVIDER_API_KEY is not set");
    let credential = Credential::new(key);
    let server = capture(Url::parse(BASE_URL).unwrap()).await;
    let context = ProviderContext::new(http_client().unwrap(), credential.clone());
    let provider = provider_at(server.url(), context);

    checks::stt_sync(&provider, &short_case()).await;

    if env::var_os("SPEAKMUX_RECORD").is_some_and(|value| value == "1") {
        let answer = server
            .last_recording("stt_sync")
            .expect("the call reached the provider");
        save(&recordings(), &answer, &credential).unwrap();
    }
}
```

A recording is saved only when `SPEAKMUX_RECORD` is exactly `1`. Any other
value, and no value, saves nothing.

`groq/live.rs` is the full example. It also shows how to record the two error
answers: one call with a key the provider does not know (`error_auth`) and
one call for a model that does not exist (`error_bad_request`).

Do not provoke a real rate limit to record `error_quota`. Build that
recording from the answer the provider documents, and say so in its `note`.
Groq's `documented_quota` in `groq/tests.rs` does this.

### 7. Run the live tests and record

Run the live tests one at a time, and seldom: every call counts against your
key's limits and may cost money. This is the command for Groq. Change the
module path for your provider:

```sh
cargo test -p speakmux-providers --lib groq::live -- --ignored --test-threads=1
```

To save the answers as recordings, set the environment variable
`SPEAKMUX_RECORD` to `1` for that run.

Then read every file under `recordings/` before you commit it. See
[Recordings](#recordings) for the rules.

If a live call fails, do not mark the capability as working. If the provider
rejected the request because it does not offer the capability, the capability
is `unsupported`: quote the provider's message in the note, and list the
capability in `unsupported` so that the adapter refuses it. Groq's
`tts.format_mp3` is an example: Groq answered that the format must be WAV.

A rejection that is about the account is not evidence either way. Terms that
were not accepted, a missing plan and a spent quota are such rejections. Fix
the account and call again. In every other case leave the capability
`planned` and write what the provider answered in the note.

A provider may also accept a parameter and ignore it: the call succeeds and
the answer is the same as without the parameter. That capability is
`unsupported` too, and the adapter refuses it locally, so that a caller does
not get a result that is silently wrong. There is no rejection message to
quote, so the note holds the observation instead: what was sent, what came
back, on which model and on which date, and whether a test repeats the call.
Do not write that the provider rejects it. Groq's `tts.speed` is an example:
Groq accepted a speed of 1.25 and of 2.0, and the speech took as long as
without one.

When the parameter has a value that asks for nothing, the adapter does not
refuse that value. A speaking speed of exactly 1.0 is sent without the
`speed` field, even to a provider that lists `Capability::Speed`.

### 8. Call `provider_conformance!`

The macro `speakmux_core::provider_conformance!` generates one test for each
capability you list. Add it to `tests.rs`:

```rust
speakmux_core::provider_conformance! {
    provider: super::provider_at,
    recordings: recordings(),
    stt: short_case(),
    cap: [stt.sync, common.error_mapping, common.quota_detection],
    unsupported: [stt.prompt],
}
```

The inputs, in this order:

| Input | What it is |
| --- | --- |
| `provider` | A function or closure that builds the provider from a base URL and a `ProviderContext`. Use `provider_at`. |
| `recordings` | The folder of the provider's recordings. |
| `stt` | An `SttCase`. Leave the line out for a provider without speech to text. |
| `tts` | A `TtsCase`. Leave the line out for a provider without text to speech. It comes after `stt`. |
| `cap` | The capabilities the provider has, as `section.key`. |
| `unsupported` | The capabilities the provider refuses, as `section.key`. The list may be empty: `unsupported: []`. |

The generated tests have exact names:

- For each entry of `cap`: `cap_<section>_<key>`, for example `cap_stt_sync`.
  The test replays the recording `<section>_<key>` (here `stt_sync`) and runs
  the check of that name. Three entries use other recordings:
  `common.error_mapping` replays `error_auth` and `error_bad_request`,
  `common.quota_detection` replays `error_quota`, and `common.outbound_proxy`
  replays `stt_sync`, `tts_synthesis` and `tts_stream` through a local HTTP
  proxy and a SOCKS5 one. List it in each call of the macro that has the
  first `stt` or `tts` case. `tts.voices` replays
  `tts_voices` when the folder has it, and needs no recording for a voice
  list that is fixed in code.
- For each entry of `unsupported`: `unsupported_<section>_<key>`, for example
  `unsupported_stt_prompt`. The test checks that the call fails with an
  `UnsupportedCapability` error and that no request was sent.

One call takes one `stt` case and one `tts` case. To check with a second clip
or a second language, call the macro again in a module of its own, so the
names do not collide. `groq/tests.rs` calls it six times, in the modules
`short`, `hindi`, `names`, `long`, `speech` and `arabic_speech`. The checker
matches a test by the provider's module and by the test's own name. The
modules in between do not matter.

Not every capability has a check. See [Capabilities](#capabilities). Listing
one without a check is a compile error that names it.

Run the tests. This is the command for Groq:

```sh
cargo test -p speakmux-providers --lib groq
```

These tests need no key and no network.

### 9. Set the statuses

Now change the statuses in the manifest to what the tests show.
[Statuses](#statuses) says what each one requires.

- A capability with a passing `cap_` test and a passing live test becomes
  `partial`, with a note such as "Recorded and live checks pass; awaiting the
  end-to-end run."
- A capability the provider refuses becomes `unsupported`, with the
  provider's message in the note. A capability the provider accepts and
  ignores becomes `unsupported` too, with the observation in the note.
- Everything else stays `planned`, with a note that says what is known.
- Set a model's `live_verified` date only if a live call to that model
  passed. If a capability was checked on one model only, say so in its note.

Do not set anything to `done`, except `docs_page` once the page exists. See
[When a capability is `done`](#when-a-capability-is-done).

### 10. Write the documentation page

Write `docs/providers/my_provider.md`. Use
[docs/providers/groq.md](../providers/groq.md) as the model. Open it with a short table of what the provider
offers and costs, then how to set it up, since that is what a new user came for. What was tested goes near the
end. The page says:

- how to get a key;
- the models, their prices and limits, and the day you read them;
- what was checked, on which models, and on which day;
- what is not supported or not verified, and why;
- which facts come from the provider's documentation and were not observed;
- how to run the live tests;
- a link to the provider's terms.

### 11. Regenerate, check and open a pull request

```sh
cargo xtask gen-providers
cargo xtask check-manifests
```

`gen-providers` rewrites `PROVIDERS.md` from the manifests. Commit it with
your change. `check-manifests` prints `N manifests ok` when everything
passes, or lists each problem with its file.

Then run the full list in [Check your work](#check-your-work) and open a
pull request. Say in it which live tests you ran and on which day. Each
provider also gets one GitHub tracking issue for discussion. When it exists,
set `tracking_issue` in the manifest to its number.

## Capabilities

A manifest lists every capability of each section it fills in. A missing key,
or a key that is not in the lists below, is an error.

The last two columns say whether `provider_conformance!` has a check for the
capability in `cap` and in `unsupported`. A capability without a `cap` check
stays `planned` today: it needs a check, or a feature, that is not built yet.
`cost_estimate` is the exception: each provider writes its own
`cap_common_cost_estimate` test of the prices in its manifest. If
a provider needs an `unsupported` check that does not exist, open an issue.

### Speech to text (`[stt.capabilities]`)

| Key | What it means | `cap` check | `unsupported` check |
| --- | --- | --- | --- |
| `sync` | Transcribe one short audio clip in a single request and return the text. | Yes | No |
| `language_hint` | Let the caller name the spoken language to improve accuracy. | Yes | Yes |
| `language_detect` | Detect the spoken language automatically and report it. | Yes | No |
| `prompt` | Accept a prompt or keyword list that biases the transcript. | Yes | Yes |
| `word_timestamps` | Return a start and end time for each word. | Yes | Yes |
| `verbose` | Return the OpenAI `verbose_json` response shape: segments, and word timestamps where supported. | Yes | Yes |
| `confidence` | Return a confidence score for the transcript. | Yes | No |
| `max_clip` | Respect the longest clip and largest file the provider accepts, and report a clear error when exceeded. | No | No |

### Text to speech (`[tts.capabilities]`)

| Key | What it means | `cap` check | `unsupported` check |
| --- | --- | --- | --- |
| `synthesis` | Turn text into speech audio in a single request. | Yes | No |
| `voices` | List the voices the provider offers and let the caller pick one. | Yes | Yes |
| `speed` | Let the caller change the speaking speed. | Yes | Yes |
| `format_wav` | Produce WAV audio. | Yes | Yes |
| `format_pcm` | Produce raw PCM audio. | Yes | Yes |
| `format_mp3` | Produce MP3 audio. | Yes | Yes |
| `format_opus` | Produce Opus audio. | Yes | Yes |
| `chunking` | Split text longer than the provider limit into pieces and join the audio. | No | No |
| `stream` | Give the audio while the provider makes it. An adapter that does not implement `stream` of `TtsProvider` waits for the whole answer; its `unsupported` check replays `tts_synthesis` and expects that. | Yes | Yes |

### Common (`[common.capabilities]`)

| Key | What it means | `cap` check | `unsupported` check |
| --- | --- | --- | --- |
| `error_mapping` | Turn provider errors into the gateway's typed errors. | Yes | No |
| `quota_detection` | Recognise rate-limit and quota-exhausted responses so the gateway can fall back. | Yes | No |
| `multi_credential` | Hold several credentials for this provider, and fail over to the next one on an authentication or quota error. | No | No |
| `outbound_proxy` | Send requests through a configured outbound proxy. The gateway does it for every adapter that uses the client of its `ProviderContext`. | Yes | No |
| `passthrough` | The gateway forwards `/passthrough/{provider}/...` to the provider's native API unchanged, using the stored credential. | No | No |
| `cost_estimate` | Estimate the cost of a request from the model's published price. | No | No |
| `recorded_tests` | Run the shared conformance suite against recorded provider responses, with no key. | Other evidence | Other evidence |
| `live_test` | Provide a live test, run by maintainers with a real key before a release. | Other evidence | Other evidence |
| `docs_page` | Have a documentation page for this provider. | Other evidence | Other evidence |

The last three are not shown by one test. [Statuses](#statuses) says what
evidence they need.

Each check function in `crates/speakmux-core/src/testkit/checks.rs` states
its contract in its doc comment. For example, `stt.sync` requires text that
is not empty, and `stt.language_hint` requires that the request carried the
language. The checks do not measure accuracy.

## Statuses

Each capability has one `status`. `<section>` is `stt`, `tts` or `common`,
and `<key>` is the capability key.

This is what `cargo xtask check-manifests` requires for each status:

| Status | Meaning | In the manifest | Evidence |
| --- | --- | --- | --- |
| `planned` | Not built yet, but intended. | A `note` that is not empty. No `live_verified` date. | Nothing. |
| `partial` | Built with known gaps, or checked by recorded and live tests but not yet through the gateway. | A `note` that is not empty. | A compiled test named `cap_<section>_<key>`, and no test named `unsupported_<section>_<key>`. |
| `done` | Built, and proven against the real provider through the gateway. | A `live_verified` date. A note is optional. | The same as `partial`. |
| `unsupported` | The provider cannot do it, or accepts the request and ignores it, and speakmux does not emulate it. | A `note` that is not empty. No `live_verified` date. | A compiled test named `unsupported_<section>_<key>`, and no test named `cap_<section>_<key>`. |

Three common capabilities have other evidence, because they are not shown by
one test:

| Capability | Evidence for `partial` and `done` | `live_verified` date for `done` |
| --- | --- | --- |
| `recorded_tests` | At least one file in `crates/speakmux-providers/src/<id>/recordings/`, at any depth. A file or folder whose name starts with a dot, such as `.gitkeep`, does not count, and a symbolic link is not followed. | Not needed |
| `live_test` | At least one compiled test whose name starts with `live_` | Needed |
| `docs_page` | The file `docs/providers/<id>.md` | Not needed |

For these three, `planned` and `unsupported` need no evidence.

A date is a quoted string in `YYYY-MM-DD` form. The last line shows one; it
is the line a maintainer writes when a capability becomes `done`:

```toml
sync = { status = "partial", note = "Recorded and live checks pass; awaiting the end-to-end run." }
prompt = { status = "unsupported", note = "The provider has no prompt parameter." }
docs_page = { status = "done" }
language_hint = { status = "done", live_verified = "2026-12-11" }
```

The checker finds names. It does not know whether a live test passed, or
whether a date is true. Those are checked by people; see
[What reviewers check by hand](#what-reviewers-check-by-hand).

### Models

A model may lower a capability for itself with a
`[models.capabilities.<key>]` table. The status is `partial`, `planned` or
`unsupported`, never `done`, and a note is required. An override has no
`live_verified` date.

A model's own `live_verified` is the date of its last passing live call.
`PROVIDERS.md` marks a model without one as untested.

### When a capability is `done`

A capability moves to `done` only after both of these pass against the real
provider:

1. A live test: one live call for the capability through the provider's code.
2. An end-to-end run: the same call through the running gateway, covering the
   public API, the chain, the usage log and the playground.

[scripts/e2e](../../scripts/e2e/README.md) has two scripts: `openai_sdk.py`
covers the public API and a chain, with checks for each provider, and
`dashboard.py` covers the playground and the usage log. The second is newer,
and no run of it is recorded yet for the capabilities that are already `done`.
Passing recorded and live tests alone leaves a capability at `partial`.

A contributor does not set `done`. A maintainer runs the live tests again
with their own account, makes the end-to-end run, and then sets `done` and
the `live_verified` date.

`docs_page` is the exception: it is `done` when the page exists.

## What the checker enforces

`cargo xtask check-manifests` works in two stages.

First it checks every manifest on its own. If any manifest breaks a rule, it
lists those findings and stops. It does not look at tests until every
manifest is valid.

Then it asks Cargo for the list of tests compiled into `speakmux-providers`,
and compares the names with what the manifests claim. It runs this command
for the list, with the path of the `Cargo.toml` at the repository root in
place of `<repository root>`. Ignored tests are in the list too:

```sh
cargo test -p speakmux-providers --lib --locked --manifest-path <repository root>/Cargo.toml -- --list --format terse
```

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
- `partial`, `planned` and `unsupported` have a note that is not empty.
- `done` has a `live_verified` date, except for `recorded_tests` and
  `docs_page`. `planned` and `unsupported` do not have one.
- A model's kind has a matching section, a model is not listed twice, and its
  price unit fits its kind (audio hours for speech to text, million
  characters for text to speech, million tokens for both).
- Each filled-in `stt` or `tts` section has at least one model of that kind
  (`SectionWithoutModel`).
- A model's capability override names a capability of its kind, is never
  `done`, has a note and has no `live_verified` date.
- A price amount is a finite number of zero or more, and its `source` is the `https://` address of
  the page it was read from (`InvalidPrice`).
- A model's `max_clip_seconds`, `max_bytes` and `max_chars`, when set, are not
  0 (`InvalidLimit`).
- A provider folder without a `provider.toml` is reported.

The evidence rules are the two tables in [Statuses](#statuses). They apply to
the provider's own capabilities, not to model overrides.

A test name is matched on its first path segment (the provider) and its last
(the test). So `groq::tests::short::cap_stt_sync` and
`groq::live::live_stt_sync` both belong to `groq`.

A test is in the list only if its module is declared and compiles. A
commented-out test, or a file the crate never compiles, is no evidence. If
Cargo cannot produce the list, for example because `speakmux-providers` does
not build, the checker reports that as a single finding and does not report
each capability as missing. A recordings folder or a documentation page that
cannot be read because of an I/O error is a finding too, never a pass. When
there are no providers, the checker does not run Cargo.

`cargo xtask gen-providers` reads the manifests only. It does not ask Cargo
for the test list.

### What reviewers check by hand

- That a named test tests the right thing. The checker finds the name; `cargo
  test` runs the test, and review reads it.
- That a recording is a real provider answer, that every edit to it is
  declared in its `note`, and that the recordings cover the capability.
- That a live test passed. The checker only finds its name. A maintainer runs
  the live tests again before anything becomes `done`.
- That `live_verified` is truthful, for a capability and for a model.
- That a capability the provider claims holds for every model that does not
  override it.
- That notes and the documentation page separate what was observed from what
  was read in the provider's documentation.
- That a documentation page says something useful.
- The release bar below.

## Recordings

A recording is one real answer from the provider. It is two files in the
provider's `recordings/` folder: `<name>.json` holds the status, the stored
headers and an optional `note`, and `<name>.body` holds the body, byte for
byte.

The rules:

- **A recording is a real provider answer,** captured by a live test with
  your own account. Do not write one by hand. The one exception is an answer
  you must not provoke, such as a rate limit: build it from the provider's
  documented answer and say so in the `note`.
- **Request headers are never stored.** The capture server keeps nothing of
  a request.
- **Only some response headers are stored:** `content-type`, `retry-after`,
  and names that start with `x-ratelimit-`. `save` drops every other header.
- **No key in a recording.** `save` takes the credential the call was made
  with. It refuses to write a recording whose body, note or stored headers
  contain that credential, and writes nothing.
- **No value that identifies an account.** `save` cannot know what else is
  private, so you must read each body. Look for request ids, organisation or
  account ids, email addresses and names. Replace such a value before the
  answer is saved, change nothing else, and declare the edit in the
  recording's `note`. Groq puts a request id in the `x_groq.id` field of
  each transcription answer. `groq/scrub.rs` replaces that one value with
  zeros and sets a note that says so. It refuses an answer it cannot clean
  with certainty: one whose id is not a string or occurs more than once, one
  that still holds `req_` followed by anything but zeros, one that says it
  is JSON and is not, and one that names an organisation. A refused answer
  fails the live test and is not saved. The parts that are not about Groq
  are in `crates/speakmux-providers/src/recording_check.rs`, for the
  scrubber of your provider: reading a body that says JSON, replacing one
  string field with zeros when it occurs exactly once, and choosing what of a
  body is searched.
- **Audio is saved as it is, and is still searched.** A speech answer is
  binary, and any bytes can occur among its samples by chance, so the samples
  cannot be searched as text. `groq/scrub.rs` searches every chunk of a WAV
  answer except the format and the samples, which is where an encoder writes
  text, and refuses an answer that says it is WAV and cannot be read as one.
  Look at the header of each audio file yourself before you commit it. Keep
  the text short, so that the file stays small.
- **Read every recording before you commit it.** Groq has a test,
  `no_recording_holds_a_key_an_organisation_an_address_or_a_request_id`,
  that checks its recordings on every run. Add one like it.

A recording name uses only ASCII letters, digits, `_` and `-`.

## The release bar

For an adapter to ship in a 0.x version, these capabilities must be `done`:

- Speech to text: `sync`, `language_hint`.
- Text to speech: `synthesis`, `voices`, `format_wav`.
- Common: `error_mapping`, `docs_page`.

Everything else can be `partial`, `planned` or `unsupported`, with a note that
says what is missing. For 1.0 these must be `done` too: `max_clip`, `chunking`,
`quota_detection`, `outbound_proxy`, `cost_estimate`, `recorded_tests` and
`live_test`.

If a provider cannot meet the bar for one side, for example it has no free
tier for speech to text or has retired a model, that side ships as
`unsupported` with the reason in the note. Alternatively the adapter moves to
the next release. Neither blocks a release.

No provider meets the bar today. No live run through a real proxy has been
reported, no cost estimate has been compared with an invoice, and `max_clip`
and `chunking` have no conformance check yet.

## Check your work

Run these from the repository root before you open a pull request:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --locked
cargo xtask check-manifests
cargo xtask gen-providers --check
cargo deny check
```

Keep `--all-features`. The conformance kit is behind the `testkit` feature
of `speakmux-core`, and the flag makes every command build it.

None of these commands runs a live test or needs a key. The same list, how to
install the tools, and the checks for `web/` are in
[CONTRIBUTING.md](../../CONTRIBUTING.md).
