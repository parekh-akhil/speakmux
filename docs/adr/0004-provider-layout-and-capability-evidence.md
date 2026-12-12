# 0004. One folder per vendor, per-model status, and evidence from the test list

## Status

Accepted, 2026-12-11.

## Context

[Record 0002](0002-provider-manifests.md) gave each provider a `provider.toml`
manifest checked by CI. Building the first adapters raises six questions that
record did not answer. They are decided together because each one changes the
manifest schema or the checker, and the first adapter cannot be written until
all six are settled.

1. **Vendors that share one wire format.** OpenAI, Groq, Together, OpenRouter
   and Mistral all speak the OpenAI audio format, so one piece of adapter code
   serves them. They still differ in homepage, terms, models, prices and in
   which capabilities work, and each must be verified live on its own.
2. **Naming a provider in a request.** A request names its model as
   `provider/model`. A user may also run several self-hosted servers that use
   the same adapter.
3. **Capabilities that differ between models.** One provider can offer word
   timestamps on one model and not on another. The manifest records a status
   per provider, not per model.
4. **A provider with no speech-to-text, or no text-to-speech.** Leaving the
   section out records that fact but not the reason.
5. **Capabilities that are not code.** A documentation page, recorded
   responses and a live test cannot be shown by a test function.
6. **How the checker finds evidence.** Today it searches `tests.rs` for the
   text `fn cap_<section>_<key>(`. A test that is commented out, or that sits
   in a file the crate never compiles, still satisfies that search.

A seventh question is where the local engine's manifest lives, since its code
is in a separate crate behind a build feature.

## Decision

### 1. Every vendor has its own folder and manifest

Each vendor is a provider in its own right, with a folder, a `provider.toml`
and a `tests.rs`, even when it shares adapter code with others:

```
crates/speakmux-providers/src/
  openai_compatible/   shared adapter code; also the provider for any
                       self-hosted or unlisted server
  groq/                provider.toml, tests.rs, and a module of a few lines
                       that builds the shared adapter with Groq's base URL
  openai/              the same, for OpenAI
  deepgram/            its own adapter code
```

The rule from milestone 1 is unchanged: id, folder name and Rust module name
are the same string. A vendor that reuses adapter code runs the shared
conformance tests against its own recorded responses, so its capability
statuses are its own.

Rejected: one `openai_compatible` manifest listing every vendor as a preset.
It would give five vendors a single status per capability and a single
verification date, which cannot be true.

### 2. A request names the provider as configured

The part before the `/` in a model string is the name of a provider entry in
`config.toml`. By default that name is the provider id, so `groq/<model>`
works with no extra setup. A user may add further entries of the same type
under names of their own, for example two self-hosted servers, each with its
own base URL and credential. Entry names use lowercase letters, digits, `-`
and `_`.

### 3. Models may lower a capability, and each model is verified

A model may override a capability with a lower status:

```toml
[[models]]
id = "example-model"
kind = "stt"

[models.capabilities.word_timestamps]
status = "unsupported"
note = "This model returns text only."
```

An override may be `partial`, `planned` or `unsupported`, and needs a note. It
may not be `done`: a status of `done` is set for the provider, and applies to
every model that does not override it.

Each model also records `live_verified`, the date of its last passing live
call. A model without one is shown as untested in `PROVIDERS.md` and in the
dashboard, and cannot be used by a feature that depends on a `done`
capability, such as the language retry.

### 4. A missing side states its reason

A provider that does not offer one side writes the reason instead of leaving
the section out:

```toml
[tts]
unsupported_reason = "The free tier has no text-to-speech."
```

A section with `unsupported_reason` has no capabilities and no models of that
kind. A manifest must contain both `[stt]` and `[tts]`, each either filled in
or carrying a reason.

### 5. Each capability names the kind of evidence it needs

| Evidence | Capabilities | What the checker looks for |
| --- | --- | --- |
| Test | Every speech-to-text and text-to-speech capability; error mapping, quota detection, multiple credentials, outbound proxy, pass-through, cost estimate | A test in the provider's module, as in point 6 |
| Recordings | `recorded_tests` | At least one file in the provider's `recordings/` folder |
| Live test | `live_test` | At least one test named `live_...` in the provider's module |
| Page | `docs_page` | `docs/providers/<id>.md` exists |

### 6. Evidence comes from the compiled test list

Provider tests are produced by one macro in `speakmux-core`. A provider lists
the capabilities it claims, and the macro generates a test named
`cap_<section>_<key>` or `unsupported_<section>_<key>` for each, calling the
shared conformance check for that capability.

`cargo xtask check-manifests` stops searching source text. It asks Cargo for
the list of compiled tests in `speakmux-providers` and compares the names with
each manifest:

- `done` and `partial` need the `cap_` test;
- `unsupported` needs the `unsupported_` test;
- `planned` needs nothing;
- a `cap_` test for a capability the manifest marks `unsupported` is an
  error, and so is the reverse.

A test appears in that list only if its module is declared and compiles, so
this also enforces that a manifest's folder is a real module. CI runs the
tests themselves as a separate step, as it does today.

### 7. The local engine's manifest lives with the other providers

The local engine keeps its code in `speakmux-local`, behind the `local-speech`
feature. Its manifest and tests live in `crates/speakmux-providers/src/local/`,
a module that re-exports the engine when the feature is on. The checker keeps
one place to look. This is revisited when the local engine is built if the
dependency between the two crates proves awkward.

## Consequences

- A user writes `groq/<model>` and `openai/<model>`, which is what they
  expect. Nobody writes `openai_compatible/...` unless they run their own
  server.
- Adding a vendor that speaks the OpenAI format needs a manifest, recorded
  responses and a few lines of code. It still needs its own live run before
  anything is marked `done`.
- `PROVIDERS.md` gains rows: one per vendor, not one per adapter.
- Per-model verification means more live calls, and a new model appears as
  untested until someone runs it. We accept this; the alternative is a status
  table that claims more than was tested.
- `check-manifests` now compiles the provider crate, so it takes longer and
  fails when the crate does not build. That failure is correct: a crate that
  does not build has no evidence.
- The manifest schema gains three optional parts: model capability overrides,
  a model's `live_verified` date, and `unsupported_reason`. No manifest exists
  yet, so the schema version stays at 1.
- The template, the add-a-provider guide and the checker's tests change in the
  milestone that implements this record.
