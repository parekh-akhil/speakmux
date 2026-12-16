# 0006. The HTTP server and the public API

## Status

Accepted, 2026-12-14.

The record was accepted before the code was written. Building the server
showed gaps, and some rules had to change. The text below states the rules as
they are built. The section "Changes since this record was first accepted"
lists what moved. [api.md](../api.md) describes the API for the people who
call it.

## Context

When this record was written the routing engine existed (decision record
0005), but nothing outside the repository's tests could reach it. The design
(section 5.1) promises an OpenAI-compatible API, so that code written for
OpenAI works by changing its base URL. Building the server raises questions
the design leaves open:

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
builds every chain and every provider before it answers a request.

It starts in this order, and stops at the first stage that finds a problem,
with every problem of that stage:

1. The file is loaded and checked. Every variable of a gateway key and of a
   provider credential must be set. The providers are built and the gateway
   keys are read. Nothing of this uses the network.
2. The address of `listen` is bound, so a port that another program holds is
   reported at once.
3. The voices of every text-to-speech model are asked for, all at the same
   time, each lookup for at most `direct_deadline_ms`. A lookup that fails or
   takes longer does not stop the start: the voice of that target is then not
   checked.
4. Every chain is built, and the server begins to answer. A client that
   connected after step 2 waits until then.

`speakmux check-config` may run on another machine than the gateway. It lists
the variables that are not set, says that `serve` would refuse to start, and
does not count them as an error.

A new `[server]` section holds its settings, each with a default and a range,
like the routing sections:

| Field | Default | Meaning |
| --- | --- | --- |
| `listen` | `"127.0.0.1:8080"` | Address and port to listen on |
| `max_request_bytes` | 26214400 (25 MiB) | Largest request body accepted |
| `default_speech_format` | `"wav"` | Audio format of speech when the request names none |
| `direct_deadline_ms` | 30000 | Deadline of a request that names `provider/model` directly |
| `header_read_timeout_ms` | 10000 | Time a client has to send the headers of a request, and the idle time of a connection between two requests |
| `body_read_timeout_ms` | 60000 | Time to read the whole body of one request |
| `write_timeout_ms` | 60000 | Time a write to a client may make no progress |
| `shutdown_grace_ms` | 10000 | Time requests in progress get once the server is told to stop |
| `max_connections` | 1024 | Most connections served at once |
| `log_provider_messages` | `false` | Whether a provider's own error text is written to the log |

`[server.auth]` holds the gateway's own keys (point 2), and `[chunking]` the
text splitting switch and its bound (point 6).
[configuration.md](../configuration.md) gives the range of each field.

The configuration is read once. A change takes effect when the server is
started again. Reloading a running server is later work.

The time limits keep one client from holding a connection by doing nothing:

- A connection whose request headers have not all arrived in time, or that
  sends nothing for that long, is closed without an answer.
- The request line and the headers of a request may have 64 KiB together. A
  client that sends more gets a bare 431, and its connection is closed. The
  headers are held in memory before a key is checked, so this bounds what a
  client without one can fill. It is fixed and not a setting: ordinary
  requests, with a long key or token too, are far below it.
- A body that has not all arrived in time gets 408 `request_timeout`. The
  limit is for the whole body, not for a gap in it, so a client that sends a
  byte now and then is stopped too.
- The limit on writes starts again whenever the operating system takes some
  of the answer, so a client that reads slowly still gets a long answer. The
  system takes an answer in steps, measured at about 458 KB on Windows and
  0.6 to 1.6 MB on Linux. A client that plays WAV at 24 kHz while it
  downloads reads 48 KB a second, so about 35 seconds can pass between two
  steps. The default is above that.
- At `max_connections` the server accepts no other connection. A client that
  connects then waits in the operating system's queue.

Only the two `POST` endpoints read a request body. No other request has its
body kept in memory. Once the key is checked, a `Content-Length` over
`max_request_bytes` gets 413 on every path.

A request answered before its body is read whole gets `Connection: close`.
This holds for a wrong key (401), a body that is too large (413), too slow
(408) or broken (400), and a body sent to an endpoint that takes none. The
server then reads and drops the rest of the body until it ends or one second
has passed (`body_read_timeout_ms` when that is shorter), however many bytes
come. Closed at once, the connection would often be reset and the client
would not see the answer. A client still sending after that may see a reset.

On Ctrl+C the server takes no new connection. Requests in progress get
`shutdown_grace_ms`; then the connections left are closed and the process
ends. A second Ctrl+C ends it at once, with exit code 130.

The server speaks HTTP/1.1 without TLS.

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
  referenced variable must be set when the server starts. A file without a
  key still loads, because a file may be checked before it is complete;
  `check-config` reports it as an error and `serve` refuses it.
- A request without a valid key gets 401 with code `invalid_api_key`, also
  for a path that does not exist: a client without a key does not learn which
  paths there are.
- Keys are compared in constant time, so the time an answer takes says
  nothing about how much of a key was right. It may say how long a key is,
  which is accepted because a key is meant to be long and random.
- `enabled = false` is allowed only while `listen` is a loopback address
  (any address of `127.0.0.0/8`, `::1` or `localhost`; an IPv4 address
  written as IPv6, such as `::ffff:127.0.0.1`, counts as that IPv4 address,
  though not every system can listen on it). Any other address with
  authentication off is a configuration error. A gateway reachable from a
  network is never open by accident.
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
provider. The name of a chain of the other kind gets 400
`chain_kind_mismatch`. The set of models is fixed at start, so memory does not
grow with what callers send.

`GET /v1/models` lists every chain and every `provider/model`, in OpenAI's
shape, and `GET /v1/models/{model}` gives one of them. `owned_by` is
`speakmux` for a chain and the provider entry otherwise. `created` is the
start of the server, because no provider says when a model was made. An extra
field, `speakmux.kinds`, says whether a model serves `stt`, `tts` or both.

OpenAI has no list of voices, so the shape of `GET /v1/audio/voices?model=` is
the gateway's own: for a `provider/model` its voices, each with `id`, `name`
and `languages`; for a chain the voices of each of its targets, grouped by
target. The lists are those read at start.

### 4. Errors

Every error answer has the OpenAI shape:

```json
{"error": {"message": "...", "type": "...", "param": null, "code": "..."}}
```

| Code | HTTP status | `type` |
| --- | --- | --- |
| `invalid_api_key` | 401 | `authentication_error` |
| `model_not_found` | 404 | `invalid_request_error` |
| `not_found` | 404 | `invalid_request_error` |
| `method_not_allowed` | 405 | `invalid_request_error` |
| `request_timeout` | 408 | `invalid_request_error` |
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

`not_found` is a path without an endpoint, `method_not_allowed` a method the
endpoint does not answer, and `request_timeout` a body that did not arrive in
time.

How a request that a chain did not answer gets its code:

- A failure the fallback rule does not let the chain move on from: the code of
  that failure.
- No target was called, because the key of every target that could be sent
  the request is set aside as rejected: `provider_auth`, as for the request
  that found the keys rejected.
- No target was called, and at least one refused the request by its limits
  (point 6): the code of the first refusal, such as 413 `input_too_large`.
  The request is at fault, not the providers.
- The chain's deadline passed: `provider_timeout`.
- Every call failed with the same code: that code. When every key is out of
  quota, the client gets 429 and can wait; when every key was refused, 502
  `provider_auth`. The one exception is `invalid_request`. A chain moves on
  from it only when a target does not know its model, so when every target
  says so the targets ran out, and the code is `chain_exhausted`.
- Anything else, such as calls that failed with different codes:
  `chain_exhausted`.

Other rules:

- `provider_auth` is 502, not 401: the client's key was fine, the gateway's
  key for a provider was refused. It carries `x-should-retry: false`, which
  the OpenAI Python SDK follows: it would otherwise repeat a 502, and a
  rejected key stays rejected.
- A 429 or 503 carries `Retry-After` in whole seconds when the gateway knows
  when a target will be tried again: the earliest end of a quota cooldown
  among the chain's targets.
- The message of `chain_exhausted` is fixed. The attempts are in a header
  (point 5).
- An error found by the gateway before any call (a request the server cannot
  read, a missing field, a body over `max_request_bytes`, a model the request
  may not name) has the same shape, with `param` naming the field when there
  is one.

### 5. What a client and a log may see

A provider's own error message can hold anything the provider chose to send.
Adapters already remove the provider key from it, but it may still name
accounts, internal hosts or other users' details.

- An error answer's `message` is fixed text chosen by the gateway for each
  case. It never holds a provider's own message, a provider URL or a key, and
  repeats nothing of the request. `param` names the field at fault when the
  gateway knows it: for a field it checked itself, and for
  `input_too_large`, `unsupported_format` and `unsupported_language` of a
  target. For `unsupported_capability` it is `voice` when the gateway refused
  a voice the target does not list, with a message that says where the voices
  are listed. It is `null` for any other `unsupported_capability` and for a
  request that a provider called invalid.
- The server writes one log line per request: time, method, path, status,
  the time the answer took, the model and the number of attempts. It writes
  one more per attempt: the target, its code, its latency and the HTTP status
  the provider answered a failure with. When the gateway itself did not send
  the request to the target, the line has the reason, which is fixed text of
  the gateway, whatever the settings say. A provider's own message is written
  only when `log_provider_messages = true`. No log line holds a header, a
  query, a request body, a prompt, a voice, audio or the text to speak.
- A client chooses the path and the method it sends, and can put a key there.
  So the line holds the path of the endpoint that answered, and `(other)` for
  a path without one. It holds the method when it is a common one, and
  `(other)` otherwise.
- Every answer, success or error, carries `X-Speakmux-Attempts`, which is
  empty when no target was tried. A request that is not valid HTTP is the
  exception: the connection answers it with a bare 400, or 431 for headers
  over the limit, without a body, this header or a log line. Equal attempts in
  a row are written once with their count. The value holds at most 1024 bytes
  and then ends with the number of attempts left out. When a provider
  answered, the answer also has `X-Speakmux-Provider`, `X-Speakmux-Model` and
  `X-Speakmux-Latency-Ms`. A key's number (`#2`) is never put in a header.
- A speech answer carries `X-Speakmux-Ignored` when the target that answered
  could not use a field of the request and was not sent it. The adapter says
  which. Today that is `instructions` and `language`, in this order, separated
  by commas.

A model name comes from the configuration or from a client, and a key pasted
in the wrong place would look like one. So a model is written in a header, a
log line, a message or a list only when it has the shape of a model name.
Each of its parts between `/` has at most 64 letters, digits, `-`, `_`, `.`
and `:`, has no run of more than 20 letters and digits, holds no UUID and does
not start as the keys of known providers do (`sk-`, `gsk_`, `AIza` and
others). Any other model is written as `(model not shown)` in a header and a
log line, and is left out of `GET /v1/models`; a request may still name it. In
the list and in the `model` of a log line, the name of a chain or a provider
entry is shown up to 32 characters. This is a guess from the shape, not a
proof: a random key without a known start, made only of short runs, would be
shown.

### 6. Limits and splitting text

A model's limits come from its kind's manifest (`max_bytes`, `max_chars`,
`max_clip_seconds`, `input_formats`, `output_formats`), the same file that
records its capabilities. The registry gives the server each kind's manifest.

Before calling a target, the engine checks the request against that target's
limits. A request over a limit is refused for that target with
`input_too_large` or `unsupported_format`, without a call, and the chain moves
on as decision record 0005 says. The check is made once for a
`provider/model`, before its keys are ordered. A refusal is in the list of
attempts with no time. It is not a call: health, the latency averages and the
retries do not see it. The `openai_compatible` kind has no limits in its
manifest, so its models are sent everything.

A clip's length (`max_clip_seconds`) is checked only for WAV; other formats
are not decoded. It is measured from the bytes of the file, not from the
length the header claims, so a header cannot make a clip look short. A WAV
clip whose length cannot be read is refused with `unsupported_format`.

A voice that a target does not offer, when the target lists its voices, is
refused for that target with `unsupported_capability`, so a chain moves on to
a target that has it.

Text longer than a target's `max_chars` is split when `[chunking]` is on (the
default):

- Text is split at the last sentence end that keeps a piece within the limit:
  `.`, `!` or `?` before whitespace, `।` or `॥` before anything, or a line
  break. Failing that, at the last space that is not a no-break space; failing
  that, at the limit, moved back so that a letter keeps its combining marks
  where there is room. No piece is empty.
- `max_pieces` (default 32) bounds the calls one text can cause. Text that
  needs more pieces is refused for that target with `input_too_large`, before
  any call.
- The pieces go to the same target one after another, so every piece has the
  same voice. A failed piece is retried by the retry policy on its own, with
  its own `max_attempts`; if the target gives up, the chain moves on and the
  next target speaks the whole text again.
- All pieces share the time of their step. A target that runs out of time
  between or during its pieces counts as cut with the time it had for the
  whole text.
- The answer of the target counts once, when its last piece has answered. For
  the `latency` strategy and `X-Speakmux-Latency-Ms`, its time is the time of
  the pieces added up, so it compares with a target that spoke the text in
  one call.
- The audio of the pieces is joined. Joining is supported for WAV and PCM of
  one sample rate, channel count and sample size. A format that cannot be
  joined is not split: the text is refused for that target with
  `input_too_large`. Pieces that turn out not to fit together are a failure of
  that target, with the code `provider_error`.

With `[chunking] enabled = false`, text over a target's limit is refused for
that target.

### 7. Defaults that the provider may not serve

The OpenAI speech API returns MP3 when the request names no format, and many
providers cannot. When a speech request leaves out `response_format`, the
gateway uses `default_speech_format` (WAV by default). A transcription request
without `response_format` gets `json`, as with OpenAI.

A field that is in OpenAI's API and that a provider cannot serve is treated by
what the client loses:

- `instructions` are sent to a target that takes them. Another target speaks
  without them, and the answer says so in `X-Speakmux-Ignored`. Refusing would
  leave a client written for OpenAI without speech.
- `language` of a speech request, a field of the gateway, is treated the same.
  Neither adapter has a place for it today.
- A transcription's `temperature` is accepted and not passed on.
- `aac` speech, server-sent events (`stream_format = "sse"`) and `srt` or
  `vtt` transcripts are refused: the client could not read the answer.
- A `verbose_json` answer has every field of OpenAI's shape. A value the
  provider did not give is `null` and is never made up. A language the
  provider names in full is written in lower case, as OpenAI does; a code is
  passed on as it is.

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
- The limits on time and connections do not stop a client that means harm. A
  client without a key can hold connection slots by connecting again each time
  it is closed, or by sending a small request such as `GET /health` every few
  seconds. The server has no limit per address. A gateway reachable from a
  network needs a reverse proxy in front of it, or another limit per address;
  the proxy also brings TLS.
- What the gateway learned of a provider is kept per chain and in memory
  (decision record 0005). Each `provider/model` named directly is a chain of
  its own here. A restart forgets it.
- Voices and languages are passed through as written until the plan that adds
  voice aliases and language detection.

## Changes since this record was first accepted

- The order of the start is written down, and the address is bound before the
  voices are asked for. Asked first, a slow provider hid a port that was in
  use.
- `header_read_timeout_ms`, `body_read_timeout_ms`, `write_timeout_ms` and
  `max_connections` are new settings. Without them one client could hold
  connections for ever without a key.
- `shutdown_grace_ms` is a new setting. The first text set no limit, and one
  stalled client kept the process from ending.
- A request refused before its body is read has the rest of it read and
  dropped for up to a second. Closed at once, clients often saw a reset in
  place of the 401, 408 or 413.
- Requests to endpoints that take no body do not have one read into memory.
  `GET /health` could be used to fill the memory without a key.
- A file without a gateway key loads, and an unset variable is not an error
  for `check-config`. A file is often checked on another machine.
- IPv4 loopback addresses written as IPv6 count as loopback.
- `stt_models` and `tts_models` replace one list of models. With one list, a
  model was offered on both sides, and a request on the wrong side called a
  provider that could not serve it.
- The shapes of the model list and the voice list are given. The first text
  did not name them.
- `not_found`, `method_not_allowed` and `request_timeout` are new codes, for
  answers that had none.
- A request that no target was called for gets the code of the refusal. It got
  `chain_exhausted`, a 503 that invites a retry that cannot help.
- Calls that all failed with one code give that code. `chain_exhausted` hid
  from the client that it only had to wait for a quota.
- `provider_auth` carries `x-should-retry: false`, so that SDKs do not repeat
  a request that cannot succeed.
- An error names the field in `param` and not in its message. Of the cases of
  `unsupported_capability` only a voice the gateway refused is named: for the
  others a target does not say which field it could not serve. A client that
  sent a voice of OpenAI could not see what was wrong.
- A request for which only rejected keys are left gets 502 `provider_auth`.
  It got 503 `chain_exhausted`, which SDKs repeat, for as long as the keys
  were set aside.
- The reason of a refusal by the gateway is always in the log. With
  `log_provider_messages` off, an operator could not see why a long text was
  refused.
- The headers of a request are held to 64 KiB. The HTTP library took about
  400 KiB for each connection, before any key was checked.
- A request that is not valid HTTP is named as the exception to the rules for
  every answer.
- The message of `chain_exhausted` does not list the attempts. They are in
  `X-Speakmux-Attempts`, whose length is now bounded.
- The log writes the path of the endpoint and a known method, or `(other)`.
  As sent, either could hold a key.
- The rule for showing a model is new, for the same reason.
- `instructions` are passed on, and `X-Speakmux-Ignored` is a new header. A
  client must be able to see that its speech does not follow them. It names
  `language` too, which had no effect and said nothing.
- `max_pieces` is a new setting. One long text could cause any number of
  calls.
- Retries are counted per piece, and latency and success per text. Counted per
  piece, a target with a small limit looked fast, and one too slow for long
  text was never set aside.
- A clip is measured by its bytes and not by its header, and one that cannot
  be measured is refused. A header could claim a shorter clip.
- Sentence ends, no-break spaces and combining marks are described. The first
  text would have cut `3.14` and parted letters from their marks.
