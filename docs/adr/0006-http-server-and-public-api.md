# 0006. The HTTP server and the public API

## Status

Proposed, 2026-12-14.

## Context

The routing engine exists (decision record 0005), but nothing outside the
repository's tests can reach it. The design (section 5.1) promises an
OpenAI-compatible API, so that code written for OpenAI works by changing its
base URL. Building the server raises questions the design leaves open:

- how a client proves it may use the gateway before the dashboard exists to
  create keys;
- what a request may name as its `model`, and what happens with a
  `provider/model` that no chain lists;
- which HTTP status and error body each gateway error code gets;
- how much of a provider's own error message a client or a log may see;
- where model limits come from and what happens when a request exceeds one;
- how long text is split for a provider that accepts only short text;
- what the server does when the caller leaves out a field that OpenAI fills
  with a default the provider cannot serve;
- which TLS crypto provider the gateway uses for its calls to providers.

Voice aliases, per-language chain variants and language detection from the
script of the text (design section 5.1) are left to a later plan. Until then
a voice is passed to the provider as written, and a language only when the
caller sends one.

## Decision

### 1. One command and one section

`speakmux serve` starts the server. It reads the same `config.toml` as
`speakmux check-config`, refuses to start on any configuration error, and
builds every chain and every provider before it accepts a request.

A new `[server]` section holds its settings, each with a default and a range,
like the routing sections:

| Field | Default | Meaning |
| --- | --- | --- |
| `listen` | `"127.0.0.1:8080"` | Address and port to listen on |
| `max_request_bytes` | 26214400 (25 MiB) | Largest request body accepted |
| `default_speech_format` | `"wav"` | Audio format of speech when the request names none |
| `direct_deadline_ms` | 30000 | Deadline of a request that names `provider/model` directly |
| `log_provider_messages` | `false` | Whether a provider's own error text is written to the log |

`[server.auth]` holds the gateway's own keys (point 2), and `[chunking]` the
text splitting switch (point 6).

The configuration is read once. A change takes effect when the server is
started again. Reloading a running server is later work.

### 2. Gateway keys

A client sends `Authorization: Bearer <key>`. The keys are listed in
`[server.auth]` as `env:NAME` references, like provider keys, and are never
written in the file.

```toml
[server.auth]
enabled = true
keys = ["env:SPEAKMUX_GATEWAY_KEY"]
```

- With `enabled = true` (the default) at least one key is required, and each
  referenced variable must be set when the server starts. A request without a
  valid key gets 401 with code `invalid_api_key`.
- Keys are compared in constant time, so the time an answer takes says
  nothing about how much of a key was right.
- `enabled = false` is allowed only while `listen` is a loopback address
  (`127.0.0.1`, `::1` or `localhost`). Any other address with authentication
  off is a configuration error. A gateway reachable from a network is never
  open by accident.
- `/health` needs no key, so a process supervisor can check the server.

The dashboard (a later milestone) will add keys created in the browser and
stored hashed, next to these.

### 3. What a request may name as its model

The `model` field is one of:

- the name of a chain of the matching kind;
- `provider/model`, where `provider` is a configured provider entry and
  `model` is a model the entry may serve on the request's side: one listed
  in its kind's manifest for that side, or one listed in the entry's
  optional `stt_models` or `tts_models` field in `config.toml`, which also
  narrow the manifest's list. The `openai_compatible` kind lists no models
  of its own, so its entries name theirs in those fields, and a model is
  served only on the side whose field lists it.

A `provider/model` is served by a one-step chain the server builds at start
for every such pair: one target per key of the entry, ordered by the entry's
strategy, with the gateway's routing sections and `direct_deadline_ms` as its
deadline. Its health and latency are its own, as for any chain.

Any other `model` gets 404 with code `model_not_found`, without calling a
provider. The set of models is fixed at start, so memory does not grow with
what callers send.

### 4. Errors

Every error answer has the OpenAI shape:

```json
{"error": {"message": "...", "type": "...", "param": null, "code": "..."}}
```

| Code | HTTP status | `type` |
| --- | --- | --- |
| `invalid_api_key` | 401 | `authentication_error` |
| `model_not_found` | 404 | `invalid_request_error` |
| `invalid_request` | 400 | `invalid_request_error` |
| `unsupported_format` | 400 | `invalid_request_error` |
| `unsupported_language` | 400 | `invalid_request_error` |
| `unsupported_capability` | 400 | `invalid_request_error` |
| `chain_kind_mismatch` | 400 | `invalid_request_error` |
| `input_too_large` | 413 | `invalid_request_error` |
| `provider_quota` | 429 | `rate_limit_error` |
| `provider_auth` | 502 | `api_error` |
| `provider_error` | 502 | `api_error` |
| `chain_exhausted` | 503 | `api_error` |
| `provider_timeout` | 504 | `api_error` |

- `provider_auth` is 502, not 401: the client's key was fine, the gateway's
  key for a provider was refused.
- A 429 or 503 carries `Retry-After` in whole seconds when the gateway knows
  when a target will be tried again: the earliest end of a quota cooldown
  among the chain's targets.
- An error found by the gateway before any call (a request the server cannot
  read, a missing field, a body over `max_request_bytes`, a model the request
  may not name) has the same shape, with `param` naming the field when there
  is one.

### 5. What a client and a log may see

A provider's own error message can hold anything the provider chose to send.
Adapters already remove the provider key from it, but it may still name
accounts, internal hosts or other users' details.

- An error answer's `message` is fixed text chosen by the gateway for each
  code. It never holds a provider's own message, a provider URL or a key.
  `invalid_request`, `unsupported_*` and `input_too_large` name the field or
  limit concerned, from the gateway's own knowledge.
- The server writes one log line per request and one per attempt: time,
  method, path, status, model, the target of each attempt, its code and its
  latency. A provider's own message is written only when
  `log_provider_messages = true`. No log line ever holds a key, a request
  body, audio or the text to speak.
- Every answer, success or error, carries `X-Speakmux-Attempts` and, when a
  provider answered, `X-Speakmux-Provider`, `X-Speakmux-Model` and
  `X-Speakmux-Latency-Ms`. A key's number (`#2`) is never put in a header.

### 6. Limits and splitting text

A model's limits come from its kind's manifest (`max_bytes`, `max_chars`,
`max_clip_seconds`, `input_formats`, `output_formats`), the same file that
records its capabilities. The registry gives the server each kind's manifest.

Before calling a target, the engine checks the request against that target's
limits. A request over a limit is refused for that target with
`input_too_large` or `unsupported_format`, without a call, and the chain moves
on as decision record 0005 says. A clip's length (`max_clip_seconds`) is
checked only for WAV, whose header gives it; other formats are not decoded.
A voice that a target does not offer, when the target lists its voices, is
refused for that target with `unsupported_capability`, so a chain moves on to
a target that has it.

Text longer than a target's `max_chars` is split when `[chunking]` is on (the
default):

- Text is split at the last sentence end (`.`, `!`, `?`, `।`, `॥`, a line
  break) that keeps a piece within the limit; failing that, at the last space;
  failing that, at the limit. No piece is empty.
- The pieces go to the same target one after another, so every piece has the
  same voice. A failed piece is retried by the retry policy on its own; if the
  target gives up, the chain moves on and the next target speaks the whole
  text again.
- The audio of the pieces is joined. Joining is supported for WAV and PCM of
  one sample rate, channel count and sample size. A format that cannot be
  joined is not split: the text is refused for that target with
  `input_too_large`.

With `[chunking] enabled = false`, text over a target's limit is refused for
that target.

### 7. Defaults that the provider may not serve

The OpenAI speech API returns MP3 when the request names no format, and many
providers cannot. When a speech request leaves out `response_format`, the
gateway uses `default_speech_format` (WAV by default). A transcription request
without `response_format` gets `json`, as with OpenAI.

### 8. TLS for calls to providers

The gateway keeps the `ring` crypto provider for rustls. It builds with only a
C compiler on every platform the project releases for, where `aws-lc-rs`
needs more build tools on some of them. rustls marks `ring` as lacking
post-quantum key exchange. When a release of rustls makes `aws-lc-rs` as easy
to build, or a provider requires post-quantum key exchange, this is decided
again. `speech::http_client()` keeps whatever provider is already installed,
so the change will be one place.

## Consequences

- Code written for the OpenAI audio API works against the gateway by changing
  the base URL and the key, for the endpoints the design lists.
- A gateway started on a non-loopback address always needs a key.
- Clients get stable codes and statuses and never a provider's raw text. An
  operator who needs that text turns on `log_provider_messages`.
- Text longer than a provider accepts is spoken in pieces by one voice, for
  the formats that can be joined.
- Limits live in one place, the manifest, and a provider's limit that changes
  is one edit there.
- A configuration change needs a restart.
- Voices and languages are passed through as written until the plan that adds
  voice aliases and language detection.
