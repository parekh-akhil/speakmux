# speakmux: design (v1)

Status: approved 2026-12-10. Project name: `speakmux` (chosen by the owner; free on
GitHub, crates.io, npm, PyPI and Docker Hub when checked on 2026-12-10; trademark registers not
searched). Tagline: "Every speech engine, one API."
Research behind this design: [providers-2026-12.md](research/providers-2026-12.md).

Items marked **(call)** were decided by the author of this document, not by the project owner,
and can be overruled.

## 1. Intent

Building a voice feature today means choosing a speech provider, writing glue code against its
API, and rewriting that glue when switching. The owner hit this moving between Deepgram, YourVoic,
MiniMax and Gnani for a voice assistant.

The gateway is a self-hosted service that puts many speech-to-text (STT) and text-to-speech (TTS)
providers, cloud and local, behind one API. Switching provider is a configuration change. A
built-in playground lets a user compare providers on latency, cost and accuracy before choosing.
It is the owner's first public open-source project, so the repository must stay clean, documented
and easy to contribute to from the first commit.

Positioning: a speech-first gateway with local engines and a comparison playground. General LLM
gateways (9router, LiteLLM, Bifrost) already route audio endpoints; none found combines native
adapters for the long tail of speech vendors, built-in local engines and side-by-side comparison.

## 2. Goals, non-goals, anti-goals

Goals for v1:

1. One OpenAI-compatible API for STT and TTS: a clip in and its text out, a text in and its speech
   out, which can be streamed; and live transcription.
2. 13 provider adapters (section 6), each behind the same trait, over several releases.
3. Local offline STT and TTS in the default build.
4. Fallback chains with deadlines, selectable per language.
5. A dashboard with STT and TTS as separate areas, providers grouped Free and Paid in each, and a
   playground in each.
6. Outbound proxy support and pass-through of provider-native APIs.
7. A machine-checked record of what every provider supports and what remains.
8. Single binary per platform, with the dashboard embedded.

Non-goals for v1 (planned later):

- Voice cloning, which came after v1: [decision record 0020](adr/0020-cloned-voices.md).
- Models that take speech and answer with speech, and text sent in pieces to be spoken. Voice agents made of the
  three steps came after v0.1 ([decision record 0021](adr/0021-voice-agents.md)).
- OAuth or subscription logins (Codex, Grok Build).
- Azure, Google Cloud and AWS adapters (service-account OAuth and SigV4), Smallest, Krutrim,
  Speechmatics, Gladia, Cartesia, Edge TTS and other unofficial routes.
- A TTS reply cache and background re-voicing (present in the owner's earlier private speech
  service; port after v1).
- Diarization, translation, batch jobs for long files.
- Multi-user accounts, teams, billing.
- Being a drop-in replacement for the owner's earlier private speech service; the owner's own
  applications move over after v1.

Anti-goals (would make the project a failure even if it works):

- A hosted service that shares one provider key among users. Several vendors' terms forbid
  reselling or hosting their API (Deepgram, ElevenLabs, Sarvam, Smallest). The gateway is
  bring-your-own-key only.
- Unfinished or undocumented code on `main`: `todo!()`, commented-out code, adapters that claim
  features they do not have.
- Marketing it as "faster". The gateway adds about a millisecond; providers take hundreds. The
  honest claims are one small binary, low memory, and provider portability.

## 3. Constraints

- Core in Rust; frontend in React with TypeScript. Decided by the owner.
- New repository, separate from the owner's other projects.
- Targets: Linux x86_64 and aarch64 (glibc), macOS x86_64 and arm64, Windows x86_64.
- No GPL code linked into the binary. Model weights are never bundled; they are downloaded on
  first use with their licence shown.
- Tests must run without any paid key.
- Licence: Apache-2.0 **(call)**. It matches sherpa-onnx and carries a patent grant.

## 4. Approaches considered

Implementation language:

| Option | For | Against |
|---|---|---|
| Python, grown from the owner's earlier private speech service | Reuses working code and tests; local models are native | Heavy install, large image, no single binary |
| TypeScript, like 9router | `npx` install, one language with the UI | Full rewrite; local models need a sidecar |
| Go | Single binary | Full rewrite; local models need a sidecar |
| **Rust core + React UI (chosen by the owner)** | Single small binary with embedded UI, low memory, local models link in through sherpa-onnx | Full rewrite; smaller contributor pool for adapters, offset by a template adapter and shared test suite |

Tracking what is done per provider:

| Option | For | Against |
|---|---|---|
| **Manifest per provider, checked by CI (chosen)** | Cannot drift from the code; generates the public status table and dashboard badges | A day or two of tooling |
| Hand-written checklist | No tooling | Drifts silently |
| GitHub issues only | Good for discussion | Not versioned with the code, not checkable |

Local engines:

| Option | For | Against |
|---|---|---|
| **sherpa-onnx, static (chosen) (call)** | One Apache-2.0 library for STT and TTS, prebuilt for every target, no GPL | Fast-moving; 2.0 was a breaking release; pin the version |
| whisper-rs plus a Kokoro crate | Familiar models | C++ toolchain per target; Kokoro crates link GPL espeak-ng |
| candle | Pure Rust | No Whisper turbo, TTS models too large |

## 5. Architecture

```
client app ──► /v1/audio/transcriptions, /v1/audio/speech   (unified API)
vendor SDK ──► /passthrough/{provider}/...                  (native API, unchanged)
browser    ──► /  (dashboard + playground, embedded)  and  /admin/api/...

            ┌──────────────── server (axum) ────────────────┐
            │ auth · routing · chain engine · usage log     │
            └──────┬──────────────────────────┬─────────────┘
                   │ SttProvider / TtsProvider traits
        cloud adapters (HTTP, via outbound proxy)     local adapter (sherpa-onnx)
```

Cargo workspace **(call)**:

| Crate | Holds |
|---|---|
| `speakmux-core` | Request and response types, `SttProvider` and `TtsProvider` traits and the error type (`speech`); the configuration schema and its loader (`config`); the chain engine with retry, fallback, health and selection (`routing`); manifest types; audio helpers |
| `speakmux-providers` | One module per cloud provider, each with its `provider.toml`, and the registry that builds providers from configuration entries (`registry`) |
| `speakmux-local` | sherpa-onnx adapter and model download manager; the library behind the `local-speech` feature |
| `speakmux-server` | axum routes, auth, pass-through, admin API, usage log, embedded UI |
| `speakmux` (binary) | Command line: guided setup, running in the background, providers and app keys, trying speech, `serve` and `check-config`. See [commands.md](commands.md) |
| `xtask` | Manifest validation, `PROVIDERS.md` generation |
| `web/` | React + Vite + TypeScript dashboard and playground |

Built so far: `speakmux-core`, `speakmux-providers`, `xtask`, `speakmux-server` with the gateway
keys, the endpoints of section 5.1, the admin API and the embedded page, `speakmux-store` with the usage
log, `speakmux-local`, which runs the models on this computer, and the `speakmux` binary with its commands
([commands.md](commands.md)). Not built: the helpers that decode audio other than WAV.

### 5.1 Public API

OpenAI wire format, so existing OpenAI SDKs work by changing the base URL. The endpoints below are
built. [api.md](api.md) describes them as they are, and
[decision record 0006](adr/0006-http-server-and-public-api.md) gives the reasons.

- `POST /v1/audio/transcriptions`: multipart `file`, `model`, optional `language`, `prompt`,
  `response_format` (`json`, `text`, `verbose_json`).
- `POST /v1/audio/speech`: JSON `model`, `input`, `voice` (optional when the chain has a
  `default_voice`), optional `response_format` (`wav`,
  `pcm`, `mp3`, `opus` and others where the provider supports it), `speed`, `instructions`,
  `language`, `stream_format` (`audio` or `sse`) for speech that is sent on while it is made.
- `GET /v1/realtime?intent=transcription`: a WebSocket for live transcription, with the messages of
  OpenAI's Realtime API ([decision record 0014](adr/0014-live-transcription.md)).
- `GET /v1/realtime?model=<agent>`: a WebSocket for a conversation with a voice agent
  ([decision record 0021](adr/0021-voice-agents.md)).
- `GET /v1/models`: every usable `provider/model` and every chain; `GET /v1/models/{model}`: one of
  them.
- `GET /v1/audio/voices?model=...`: voices for a TTS model.
- `GET /health`.

`model` is either `provider/model` (for example `deepgram/nova-3`) or the name of a chain (for
example `default-stt`). Responses carry `X-Speakmux-Provider`, `X-Speakmux-Model`,
`X-Speakmux-Latency-Ms` and `X-Speakmux-Attempts`, `X-Speakmux-Language` when the language of the
request is known, `X-Speakmux-Ignored` when a field of a speech request was not used, and
`X-Speakmux-Streamed` for speech that is sent on while it is made
([decision record 0013](adr/0013-streamed-speech.md)). Errors use the OpenAI error shape with a stable gateway `code`:

| Group | Codes |
|---|---|
| The request | `invalid_api_key`, `not_found`, `method_not_allowed`, `request_timeout`, `model_not_found`, `chain_kind_mismatch`, `invalid_request`, `input_too_large`, `unsupported_format`, `unsupported_language`, `unsupported_capability` |
| The providers | `provider_auth`, `provider_quota`, `provider_timeout`, `provider_error`, `chain_exhausted` |

`provider_error` covers a provider that could not be reached, answered with something unreadable, or
failed with an error of its own. `chain_kind_mismatch` is the code of a speech-to-text request sent
to a text-to-speech chain, or the other way round. [api.md](api.md#errors) has the HTTP status of
each code.

Voice and language for TTS **(call)**. Built as
[decision record 0007](adr/0007-voices-and-languages.md) states; this is the short form:

- The config defines named voice aliases, each mapping to one voice per provider entry or
  `provider/model`, and optionally per language. A chain may set a `default_voice`, used when a request has no `voice`. A step does not
  fix a voice of its own: one alias for the chain covers every target.
- `voice` in a request is resolved in this order: an alias name; otherwise the provider's own voice,
  passed on as written, for a chain as for a `provider/model`. An unknown name is not replaced with a
  default voice, which would answer in a wrong voice without saying so.
- `GET /v1/audio/voices?model=<chain>` returns the voices of each target of the chain and the aliases
  that have a voice for a target a request to it can reach; with `provider/model` it returns that provider's voices and its
  aliases.
- The speech request accepts an optional `language` field, a gateway extension to the OpenAI shape.
  When absent, the language is found from the script of the input text (22 scripts stand for a
  language by default, and two more can be named), otherwise it is the
  chain's `default_language`. The language chooses the voice of an alias, may hand the request to
  another chain named in the chain's `languages`, and is handed to the provider's adapter. The answer
  names it in `X-Speakmux-Language`, and in `X-Speakmux-Ignored` only when the client sent it and the
  adapter did not use it.

A `voice` that is no alias is the provider's own voice and is passed on as written. A target that
lists its voices and does not have it refuses the request, and so does a target that an alias has no
voice for. A chain then moves on to the next target.

Clients authenticate with gateway API keys (`Authorization: Bearer`): environment variables named in
`config.toml`, or access keys made on the web page, one per app, which the store keeps as a hash.

### 5.2 Provider traits

Each adapter implements `SttProvider`, `TtsProvider` or both. A provider declares, per model,
its limits (max clip seconds, max bytes, max characters, accepted input formats, output formats,
languages). The core enforces limits before calling, splits long TTS text into chunks at sentence
boundaries and joins the audio, and maps every provider failure to the shared error type. All of
this is built. The language of a request is compared with the languages a model's manifest lists, and
a target that does not list it is refused with `unsupported_language`; this is on by default and
`enforce` in `[language]` turns it off. Audio can be joined in WAV and PCM.

An adapter whose provider sends speech while it makes it implements `TtsProvider::stream`; the
default gives the whole answer as one piece. The engine commits to a target at the first sound:
before it, retries and fallback work as for any request, and after it a failure breaks the speech off
([decision record 0013](adr/0013-streamed-speech.md)).

An adapter whose provider transcribes speech while it is spoken implements `SttProvider::live`; the
default refuses, so a chain passes over the target. The engine commits to a target when its session is
open, and the client's audio is brought to a rate the provider takes
([decision record 0014](adr/0014-live-transcription.md)).

An STT clip over a model's limit is not split **(call)**: that step fails with `input_too_large`
and the chain moves to the next target or step. "Max clip handling" in the manifest means this check.
The length in seconds is checked for WAV only, because other formats are not decoded.

Authentication is part of the adapter, not the core: an adapter receives its credential and a
prepared HTTP client and builds its own requests. This keeps room for header keys, Basic auth,
signed requests and token exchange without changing the trait.

One generic `openai_compatible` adapter serves OpenAI, Groq, Together, OpenRouter, Mistral and
self-hosted servers. Each vendor still has its own folder, manifest and tests, and reuses the
shared adapter code with its own base URL; see
[decision record 0004](adr/0004-provider-layout-and-capability-evidence.md).

### 5.3 Chains

A chain is an ordered list of steps. It serves speech to text or text to speech (`kind`), and it
has an overall deadline, which is required. A step holds one or more `provider/model` targets, a
strategy for choosing among them (`ordered`, `round_robin` or `latency`) and, when it sets one, a
deadline of its own; a step without one has the chain's. A failed call is retried with exponential
backoff when the same request may succeed, and otherwise the chain moves to the next target or
step; a key that was rejected or is out of quota, and a target that keeps failing, are skipped for
a cooldown period. Each of these behaviours has its own switch. The rules are in
[decision record 0005](adr/0005-routing-retries-and-health.md), and [routing.md](routing.md)
walks through them with examples.

A provider entry may hold several credentials, each one a target of its own. The entry's own
strategy orders them, and after a failure the next credential is tried before the chain moves on
to another provider.

Health and measured latency are kept per chain, in memory.

A chain may send a language to another chain: `[chains.<name>.languages]` maps a language code
to the chain that runs it, one hop only, and a request without a known language stays on the
chain it named. See [configuration.md](configuration.md#voices-and-languages) and
[decision record 0007](adr/0007-voices-and-languages.md).

Planned and not built yet: for STT a chain may enable a language retry: when the detected language
is outside the configured set, the clip is re-run forced to each configured language and the most
confident result is kept. The retry runs inside one step, against the same model, and counts against
that step's deadline. It is allowed only on a model whose manifest marks confidence score and
language auto-detect as `done`; enabling it elsewhere is a config error at start **(call)**.
Confidence is therefore an optional field of the STT result, never compared across providers.

### 5.4 Configuration and storage

- `config.toml` is the source of truth for providers, chains, proxies and server settings. The
  dashboard edits the same file and preserves comments. Editing the file by hand and reloading
  gives the same result as using the dashboard.
- Built so far: the provider entries, the chains and the routing sections (`[retry]`,
  `[fallback]`, `[health]`, `[latency]`), each of which can be set for the whole gateway and
  overridden on one chain, and the gateway's own settings (`[server]`, `[server.auth]`,
  `[chunking]`). `speakmux serve` runs the gateway from the file. Anything the loader does not
  understand is an error with its file, line and column; nothing is ignored.
  `speakmux check-config` checks a file and prints what it will do.
  [configuration.md](configuration.md) lists every field. The web page changes services, keys and
  routes in the file, and reloads a file changed by hand, without a restart; `[admin]`, `[store]` and
  part of `[server]` take effect at the next start.
- A secret is referenced as `env:NAME` and is never written in `config.toml`. A provider entry
  needs at least one such reference; only the models on this computer (`kind = "local"`) have none. A key pasted on the web page goes to a `secrets.toml`
  with owner-only permissions and is referenced as `secret:NAME`. Secrets are never written to logs
  or returned by the admin API after entry. **(call)**
- A SQLite file holds the usage log, the admin password's hash, the sessions and the access keys.
  Saved playground runs are not built.
- The server binds `127.0.0.1` by default, and needs a gateway key on any address that is not a
  loopback address. The dashboard needs an admin password set on first run.
  **(call)**

### 5.5 Proxies

- Outbound: named HTTP, HTTPS or SOCKS5 proxies in the config; a provider or a single credential
  can be assigned one. All calls for that provider, including pass-through, use it. Built;
  [proxies.md](proxies.md) and [decision record 0017](adr/0017-proxies-and-pass-through.md)
  say how.
- Pass-through: `/passthrough/{provider}/{path}` forwards the request to the provider's native
  API unchanged, replacing the client's gateway key with the stored provider credential. It is
  logged and uses the outbound proxy; it has no fallback. HTTP only in v1; WebSocket upgrade is
  refused with a clear error. Available for providers whose auth is a static header.

### 5.6 Local engines

sherpa-onnx, statically linked, exact version pinned. Models: Whisper (base and large-v3-turbo),
Meta's Omnilingual (300M and 1B, for the many languages Whisper writes badly or not at all, Gujarati among them)
and NVIDIA's Parakeet v3 (quick, 25 languages of Europe) for STT; Supertonic 3 (English, Hindi and 29 other languages) and Paradee 1.3 (tiny; English, Hindi, French
and Spanish) for TTS. sherpa-onnx cannot run Paradee, so speakmux does, with the ONNX Runtime inside it. Kokoro was planned and
left out: it skips words it does not know, such as Indian names. A download manager fetches a model
when its owner asks, never during a request, into a models directory, verifies its checksum, and
shows its licence first. Local Gujarati TTS is `unsupported` in v1 (the available weights are
non-commercial or need GPL code). The gateway runs the models in a process of its own, because the
library can end the process it is in ([decision record 0016](adr/0016-local-engines.md)).

Builds: the default release includes `local-speech`; a lite build without it is published for
small targets and for contributors who only touch cloud adapters.

### 5.7 Audio handling **(call)**

- The playground records 16 kHz mono WAV in the browser, so the server needs no Opus decoder.
- The server decodes WAV, MP3, FLAC and Ogg Vorbis for resampling to what a provider or local
  engine needs. Other formats are forwarded as-is to providers that accept them and rejected with
  `unsupported_format` otherwise.
- TTS output: WAV and PCM are always available (converted in the core). MP3 and Opus are returned
  only when the provider produces them natively.

Built so far: the server reads the header of a WAV file, for its length, and joins WAV and PCM
pieces. It decodes, resamples and converts nothing: a clip is sent to a provider as it came, or
refused with `unsupported_format`, and speech comes in a format only when the provider gives that
format. When a request names no format, the gateway asks for `default_speech_format`, WAV unless the
configuration says otherwise.

### 5.8 Dashboard and playground

```
Speech-to-Text                          Text-to-Speech
├─ Providers (Free | Paid)              ├─ Providers (Free | Paid)
├─ Chains                               ├─ Chains
└─ Playground                           └─ Playground
Settings: Gateway API keys · Outbound proxies · Pass-through · Usage · Local models
```

- Grouping: Free means usable without paying (local engine, recurring free quota, or signup
  credit) with a badge saying which; Paid means payment from the first request. The group is
  recorded per capability in the manifest, so a provider can be Free for STT and Paid for TTS.
- STT playground: press Speak, press again to stop; the clip is sent to every selected provider.
  Each result shows transcript, detected language, latency and estimated cost. If the user enters
  the reference text, word error rate is shown per provider.
- TTS playground: type text, pick providers and voices, press Generate. Each result shows a
  player, latency, audio length and estimated cost, with an optional 1 to 5 rating saved locally.
- Usage: per request time, kind, provider, model, audio seconds or characters, latency, for streamed
  speech the time to its first sound and for a live transcription to its first words, outcome and estimated cost. Audio and text are not stored. A store that keeps them when the user turns
  it on is a later idea, outside v1: it needs disk limits, a delete flow and a privacy notice, and
  nothing in v1 needs it ([decision record 0010](adr/0010-gnani-and-prices.md)).

Cost estimates come from prices recorded in each manifest with an "as of" date. A price is per
hour of audio, per million characters or per million tokens of each kind (audio and text, in and
out), in dollars or rupees; it may bill a minimum length, add a price for a prompt, and change on a
set day. A provider's own token counts are used when it gives them. Rupees are converted to
dollars at `inr_per_usd` of `[usage]`, which each logged request keeps
([decision record 0010](adr/0010-gnani-and-prices.md)).

An owner may set a price of their own for any model of an entry in `[prices]`, which replaces the
manifest's. Where a service reports what it billed through its API, the gateway reads it after the
request with the same key and shows it beside the estimate, and sums count it in place of the
estimate. Only Deepgram reports a bill per request; OpenAI reports costs by day, which the gateway
does not read yet; the others show a bill only on their own sites
([decision record 0011](adr/0011-billed-costs-and-prices.md)).

How the page is built, signed in to and tested is decided in
[decision record 0009](adr/0009-web-app-and-admin-api.md); the pages are drawn in
[the design mockup](frontend-design/README.md).

### 5.9 Monitoring

Off until the owner turns it on. The gateway counts requests, errors, delays and estimated cost from the rows of
the usage log. Prometheus reads them at `/metrics`, or the gateway sends them to an OpenTelemetry collector. An
app's key does not open them, and they hold no text, audio, key or name of an app. Built;
[monitoring.md](monitoring.md) and [decision record 0018](adr/0018-monitoring.md) say how.

### 5.10 Usage counts for the project

One report a week with the version, the kind of system, the kinds of provider and the number of requests in
steps. Off until the owner says yes, with no number that stays with a gateway. The gateway's side is built and has
no address to send to yet; [telemetry.md](telemetry.md) and
[decision record 0019](adr/0019-usage-counts.md) say how.

## 6. Providers in v1

| Adapter | STT | TTS | Group |
|---|---|---|---|
| Local (sherpa-onnx) | yes | yes | Free |
| OpenAI-compatible (OpenAI, Groq, Together, OpenRouter, Mistral, self-hosted) | yes | yes (not OpenAI: its speech endpoint shuts down on 2027-01-06) | Free (Groq) / Paid |
| Deepgram | yes | yes | Free (credit) |
| Gemini API | yes | yes | Free |
| Cloudflare Workers AI | yes | yes | Free |
| Gnani Vachana | yes | yes | Free (credit) |
| Sarvam | yes | yes | Free (credit) |
| YourVoic | yes | yes | Free (monthly) |
| AssemblyAI | yes | yes | Free (credit) |
| ElevenLabs | yes | yes | Free (non-commercial) / Paid |
| Soniox | yes | yes | Paid |
| MiniMax | yes | yes | Paid |
| xAI | yes | yes | Paid |

Known provider limits the adapters must handle: Sarvam and Gnani sync STT about 30 s; TTS input
limits of 2,048 (Gnani) and 2,500 (Sarvam) characters; Gemini uses its Interactions endpoint for
both sides, with the clip inline as base64 and `"store": false`, and returns 24 kHz WAV or headerless
PCM, base64 in JSON ([decision record 0008](adr/0008-deepgram-and-gemini.md)); Deepgram takes the
clip as the raw body and its key as `Authorization: Token`, and has a 2,000-character speech limit;
Cloudflare is not OpenAI-shaped; AssemblyAI async STT needs polling.

## 7. Provider manifests and status tracking

Each adapter folder has a `provider.toml`:

- identity: id, name, homepage, docs URL, terms URL, auth scheme. The id is snake_case (a
  lowercase letter, then lowercase letters, digits and `_`, such as `openai_compatible`),
  because it is also the name of the adapter's Rust module and must equal its folder name;
- per capability a status of `done`, `partial`, `planned` or `unsupported`, with a note when not
  `done`;
- per model: limits, languages, formats, price and "as of" date (with its unit, token rates, a
  minimum billed length and a prompt add-on where the provider has them, and the prices that
  follow from a set day), Free or Paid group and badge.

Capabilities tracked:

- STT: sync transcription, language hint, language auto-detect, prompt or keywords, word
  timestamps, verbose response, confidence score, max clip handling, live transcription and its
  words so far.
- TTS: synthesis, voice list, speed, each output format, long-text chunking, streaming.
- Common: error mapping, rate-limit and quota detection, multiple credentials, outbound proxy,
  pass-through, cost estimate, recorded-response tests, live test, documentation page.

Rules enforced by `cargo xtask check-manifests` in CI:

1. Every adapter has a manifest and every manifest has an adapter.
2. A capability marked `done` has a passing conformance test with that capability's tag.
3. A capability marked `unsupported` returns the matching typed error, also tested.
4. `PROVIDERS.md` and the dashboard badges are generated from the manifests; CI fails if the
   committed `PROVIDERS.md` is out of date.

Release bar for the 0.x versions (decided by the owner on 2026-12-27). For an adapter to ship, these
must be `done`: sync transcription and language hint (STT); synthesis, voice list and WAV output
(TTS); error mapping and the documentation page. Everything else may be `partial`, `planned` or
`unsupported`, with a note that says what is missing, and `PROVIDERS.md` shows it. The adapter for
servers of the user's own has no vendor to be checked against: it ships as untested and says so.

Release bar for 1.0 **(call)**. These must be `done` too: max clip handling (STT); long-text chunking
(TTS); rate-limit and quota detection, outbound proxy, cost estimate, recorded-response tests and
live test.

If verification shows a provider cannot meet the bar for STT or TTS (for example a free tier without
STT, or a retired model), that side ships as `unsupported` with the reason, or the adapter moves to
the next release; neither blocks a release.

Recordings for the conformance suite are real provider responses, captured using the
maintainer's own provider accounts. There is one exception: when provoking the real answer is
not reasonable, as with a rate-limit answer, the recording may be built from the answer the
provider documents. Such a recording says so in its `note`.

A capability is marked `done` only after both of these pass against the real provider (decided
by the owner): a smoke test (one live call per capability through the adapter) and an end-to-end
test (the same call through the running gateway: public API, chain, usage log, and the
playground). `scripts/e2e/openai_sdk.py` covers the public API and a chain, and
`scripts/e2e/dashboard.py` the playground and the usage log. No run of the second is recorded for the
capabilities that are `done` today, so it is still to be made for them. Passing recorded-response
tests alone leaves it at `partial`. The manifest records the date of the last passing live run in two
places, both named `live_verified`: on a capability, where a `done` capability backed by a test or a live test must have it, and on each
model, as the date of that model's last passing live call. A model without the date is listed
as untested.

Each provider also has one GitHub tracking issue that links to its manifest, for discussion.

## 8. Standards

Code:

- Rust: `rustfmt`; `clippy` with warnings as errors; no `unwrap`, `expect` or `panic!` outside
  tests; typed errors (`thiserror`); `cargo-deny` for licences and advisories; minimum supported
  Rust version stated and tested.
- Frontend: TypeScript strict mode, ESLint, Prettier; no `any`.
- No `todo!()`, `unimplemented!()`, `dbg!` or commented-out code on `main`. Clippy denies the
  first three in CI; commented-out code is a review rule, since nothing checks it.
  Unfinished work is recorded as `planned` or `partial` in a manifest.

Tests:

- Unit tests for the core (chain engine, chunking, error mapping, config).
- A shared conformance suite that every adapter runs against recorded provider responses, so no
  key is needed. Recordings are scrubbed of secrets.
- Live tests behind a flag, run by maintainers with real keys before a release.
- Frontend component tests and one end-to-end run of each playground against a fake provider.

Documentation:

- Every public Rust item has a doc comment (`#![deny(missing_docs)]` on library crates), including
  an example on each trait and a "how errors arise" note on fallible functions.
- Exported TypeScript functions, components and types have TSDoc comments.
- The API is described by an OpenAPI document generated from the code and served at `/docs`.
- User documentation in `docs/`: install, configuration reference, one page per provider
  (generated skeleton from the manifest plus hand-written notes), chains, proxies, playground,
  local models.
- Contributor documentation: `CONTRIBUTING.md`, an "add a provider" guide with a template
  adapter, architecture overview, and decision records in `docs/adr/`.
- A documentation change is part of the same pull request as the code change; the pull request
  template has a checkbox for it.

Repository:

- `README.md`, `LICENSE`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, `CHANGELOG.md` (Keep a Changelog),
  issue and pull request templates, conventional commits, semantic versioning.
- README and repository description spell out "speech-to-text" and "text-to-speech" and include
  "OpenAI-compatible", "Whisper", "TTS", "ASR", "AI gateway", "voice AI" and "self-hosted".
  GitHub topics: `speech-to-text`, `text-to-speech`, `tts`, `asr`, `whisper`,
  `openai-compatible`, `ai-gateway`, `voice-ai`, `voice-agent`, `self-hosted`, `rust`.
- CI on every pull request: format, lint, tests, manifest check, docs build, licence check,
  frontend lint and tests, and builds for all targets.
- Releases: binaries for all targets (default and lite), a Docker image, checksums.
- The repository is public from the first commit (decided by the owner), on the owner's GitHub
  account, as `speakmux`. The crates.io and npm names are reserved the same day
  the repository is created.
- Funding: a `.github/FUNDING.yml` gives the repository a Sponsor button. GitHub Sponsors for
  recurring support and Buy Me a Coffee for one-off support, linked from the README and the
  dashboard's About page; Open Collective is added if funds ever need to be shared among
  contributors **(call)**. Donations fund the project; they never buy access to a provider key
  (see anti-goals). Payout availability for the owner's country is checked when the accounts are
  set up.

## 9. Order of work

The implementation plan should be written per milestone; each ends with CI green and docs updated.

1. Repository skeleton, standards, CI, manifest schema and `xtask`, template adapter.
2. Core types, traits, chain engine, config; the OpenAI-compatible adapter, verified live
   against Groq; the public API. This milestone is built in three plans:
   - 2a (done): the provider interface, the conformance kit, the OpenAI-compatible adapter and
     Groq. [Plan](plans/2026-12-11-m2a-provider-interface-and-groq.md).
   - 2b (done): configuration and routing. The configuration schema, the provider registry,
     retry, fallback, health, selection, the chain engine and `speakmux check-config`.
     [Plan](plans/2026-12-12-m2b-config-and-routing.md).
   - 2c (done): limits and chunking, the HTTP server, the public API, and the end-to-end run that
     lets a capability reach `done`. [Plan](plans/2026-12-14-m2c-server-and-public-api.md),
     [decision record 0006](adr/0006-http-server-and-public-api.md).
   - 2d (done): voice aliases, chains for a language and language detection from the script of
     the text (section 5.1). [Plan](plans/2026-12-16-m2d-voices-and-languages.md),
     [decision record 0007](adr/0007-voices-and-languages.md).
3. (Done.) The Deepgram and Gemini adapters. They came early because their wire formats differ
   from OpenAI's and from each other, so they tested the provider traits before the dashboard was
   built on them. Both passed their live runs on 2026-12-20, and the tests replay the answers
   recorded then. [Plan](plans/2026-12-18-m3-deepgram-and-gemini.md),
   [decision record 0008](adr/0008-deepgram-and-gemini.md).
4. The web app and the admin API, joined into one milestone and built in eight stages, playground
   first: 4a the web foundation with the Speak and Listen playgrounds on the public API, 4b admin
   sign-in and reading the gateway, 4c the usage log and cost estimates, 4d changing settings
   without a restart, 4e access keys for apps, 4f release quality, 4g voices, languages, Deepgram
   and Gemini on the page, and 4h the models each key can use.
   [Plan](plans/2026-12-19-m4-web-app-and-admin-api.md),
   [stage 4g](plans/2026-12-20-m4g-voices-languages-and-services.md),
   [decision record 0009](adr/0009-web-app-and-admin-api.md).
5. (Joined into milestone 4.)
6. The remaining cloud adapters, and the other vendors that use the OpenAI-compatible adapter.
   Started with stage 6a: Gnani, and the prices left from milestone 5 (prices in tokens and
   rupees, on set days, with minimums and prompt add-ons, and the rating on Speak). Gnani's live
   tests and its run through the gateway passed, last on 2026-12-24.
   [Plan](plans/2026-12-21-m6a-gnani-and-prices.md),
   [decision record 0010](adr/0010-gnani-and-prices.md).
   Stage 6b (built; its two live tests of Deepgram's bill have not run): what Deepgram billed for
   each request, and prices of the owner's own.
   [Plan](plans/2026-12-21-m6b-billed-costs.md),
   [decision record 0011](adr/0011-billed-costs-and-prices.md).
   Stage 6c: OpenAI, speech to text with `gpt-transcribe` (built; its live tests passed on
   2026-12-24, and the suite replays their answers), and what OpenAI billed by day (built).
   [Plan](plans/2026-12-21-m6c-openai.md).
   Sarvam, speech to text and text to speech (built; its live tests have not run).
   Stage 6d, before the other cloud adapters so that each is built once: streamed speech and live
   transcription, in eight parts. Part 1, streamed speech in the gateway, and part 2, the adapters of
   Deepgram, Gemini and Gnani, are built. Part 3, streamed speech on the page, part 4, live transcription with Deepgram,
   part 5, the same with Gemini and Gnani, and part 6, live transcription on the page, are built too. The live tests of all
   have passed.
   [Plan](plans/2026-12-23-m6d-streaming.md),
   [decision record 0013](adr/0013-streamed-speech.md),
   [decision record 0014](adr/0014-live-transcription.md).
   Stage 6e, beside it: the command line, so that the gateway runs in the background and is set up from
   a terminal. Its five parts are built.
   [Plan](plans/2026-12-24-m6e-command-line.md),
   [decision record 0015](adr/0015-commands-and-the-running-gateway.md).
7. Local engines and the model download manager, in five parts, all built: the speech library, the
   downloads, speech to text, text to speech and the page. [Plan](plans/2026-12-25-m7-local-engines.md),
   [decision record 0016](adr/0016-local-engines.md).
8. Outbound proxies and pass-through, in four parts. Parts 1 and 2, the proxies, are built: in the
   settings file, on the web page and in the commands. So is pass-through, parts 3 and 4, in the same places.
   [Plan](plans/2026-12-24-m8-proxies-and-pass-through.md),
   [decision record 0017](adr/0017-proxies-and-pass-through.md).
9. Release packaging, user documentation, first public release: 0.1.0, with the adapters built so far
   and the local engines. [release.md](contributing/release.md) says how a release is made. The cloud
   adapters left of milestone 6 follow in later releases, as section 7 allows.
10. Monitoring for the owner, and usage counts for the project that are sent only by who turns them on, in six
   parts. Parts 1 to 3, the monitoring, part 4, the counts in the gateway, and part 5, the receiver in
   `counts/`, are built.
   [Plan](plans/2026-12-27-m10-monitoring-and-usage-counts.md),
   [decision record 0018](adr/0018-monitoring.md), [decision record 0019](adr/0019-usage-counts.md).

## 10. Left to the builder

- Crate choices inside the stated stack (HTTP client, SQLite binding, audio decoding, embedding
  the UI), provided licences pass `cargo-deny`.
- Internal module layout within each crate.
- Dashboard visual design, within the structure in 5.8.
- The exact `provider.toml` schema and conformance test tagging.
- Verifying, per provider, the facts marked UNVERIFIED in the research file before coding its
  adapter, and recording the result in the manifest.
