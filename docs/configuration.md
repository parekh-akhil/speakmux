# Configuration

speakmux reads one file, `config.toml`. It names the providers, the chains that route requests
through them, the switches of the routing behaviours, and the settings of the gateway itself:
where it listens, the keys a client must send, and whether long text is split.

Two commands read it. `speakmux serve` runs the gateway from it, and `speakmux check-config` checks
it and prints what it will do. Both take `--config <PATH>`, and read `config.toml` in the home folder
of speakmux without it: `.speakmux` in your own folder ([which settings
file](commands.md#which-settings-file)). After a change by hand, run `speakmux restart`, or choose
**Health check** on the web page and reload the file.

The [README](../README.md#without-the-setup) has a small file to begin with. What a client may send to
the gateway is described in [api.md](api.md). How a request moves through a chain is described in [routing.md](routing.md). The reasons for the
rules are in decision records [0005](adr/0005-routing-retries-and-health.md) (routing) and
[0006](adr/0006-http-server-and-public-api.md) (the server).

## Rules for the whole file

- The file is [TOML](https://toml.io).
- Nothing is ignored. An unknown key, a missing key, a value of the wrong type or out of range, or
  an entry written twice stops loading. The error gives the file, the line, the column and what
  is allowed.
- A secret is never written in the file. A credential is a reference to an environment variable
  (see [Secrets](#secrets)).
- A name of a provider entry, of a chain, of a voice agent or of a proxy is 1 to 64 characters: lowercase letters, digits, `-`
  and `_`.
- An empty file is valid: it defines no provider and no chain, and every section has its
  defaults.
- Authentication is on unless the file turns it off. A file without a gateway key loads and is
  served, but only with access keys made on the web page: until one is made, every app is refused.
  `speakmux check-config` notes such a file. To let apps in without a key, set `enabled = false`
  while the gateway listens on a loopback address (see [`[server.auth]`](#serverauth)).
- The gateway starts only when the variable of every credential, of every voice agent's language model, of every proxy's user name and
  password and, while authentication is on, of every gateway key is set.

## Provider entries: `[providers.<name>]`

One table per provider entry. A chain refers to an entry by its name.

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `kind` | The entry's name | `deepgram`, `gemini`, `gnani`, `groq`, `local`, `openai`, `openai_compatible` or `sarvam` | Which adapter serves the entry (see the kinds below). Follows the rule for names |
| `base_url` | None | An absolute `http://` or `https://` URL with a host, and no user name, password, query or fragment | Where the provider's API is. Required for `openai_compatible`. Refused for `deepgram`, `gemini`, `gnani`, `groq`, `openai` and `sarvam`, whose addresses are fixed |
| `credentials` | None; required but for `local`, which takes none | A list of at least one `env:NAME` or `secret:NAME`, none twice | The keys of the entry. Each one is tried as a target of its own |
| `strategy` | `"ordered"` | `"ordered"`, `"round_robin"`, `"latency"` | The order in which the entry's credentials are tried |
| `stt_models` | None | A list of models, none twice, each following the rule for the model of a target (see [Chains](#chains-chainsname)) | The speech-to-text models a request may name directly as `<entry>/<model>`. For every kind but `openai_compatible`, whose manifests list their models, the list chooses among the manifest's speech-to-text models, and any other model is an error, also one the manifest lists for text to speech; without the list the entry serves every speech-to-text model of the manifest. For `openai_compatible`, which lists none of its own, the list names the server's speech-to-text models, and without it the entry serves none directly |
| `tts_models` | None | As `stt_models` | The same for text to speech |
| `proxy` | None | The name of a [`[proxies.<name>]`](#proxies) table, or `"direct"` | The proxy that calls for this entry go through, in place of the one of [`[network]`](#network). `"direct"` means none |
| `key_proxies` | None | A table from keys of `credentials`, written as they are there, to what `proxy` allows | The proxy of single keys, in place of the entry's: `key_proxies = { "secret:DEEPGRAM_KEY_2" = "paris" }` |
| `passthrough` | `"off"` | `"off"`, `"speech"`, `"all"` | What apps reach of the provider's own API at [`/passthrough/<entry>/`](api.md#passthroughprovider): nothing, its speech endpoints and list of models, or every address of it with your key, also those that change or delete what your account holds. `check-config` warns about `"all"` |
| `display_name` | None | 1 to 60 characters in any script, not only spaces, without control or invisible characters (the zero-width joiner and non-joiner are allowed) | The name the web page shows for the entry. The file and requests keep using the entry's name |

```toml
[providers.groq]
credentials = ["env:GROQ_KEY_1", "env:GROQ_KEY_2"]
strategy = "round_robin"

[providers.server]
kind = "openai_compatible"
base_url = "http://127.0.0.1:8000/v1"
credentials = ["env:SERVER_KEY"]
stt_models = ["whisper-small"]
tts_models = ["piper-en"]

[providers.local]
```

The first entry has no `kind`, so its kind is its name, `groq`. The last one is the models on this computer,
which need nothing else. To have two entries of one kind,
give each a name of its own and set `kind`.

The kinds, and where each sends its requests:

| Kind | Address | Models of its manifest | Page |
| --- | --- | --- | --- |
| `deepgram` | `https://api.deepgram.com/v1`, fixed | `nova-3` (speech to text), `aura-2` (text to speech) | [Deepgram](providers/deepgram.md) |
| `gemini` | `https://generativelanguage.googleapis.com/v1beta`, fixed | `gemini-3.5-transcribe` (speech to text), `gemini-3.8-flash-tts` and `gemini-3.8-flash-lite-tts` (text to speech) | [Gemini API](providers/gemini.md) |
| `gnani` | `https://api.vachana.ai`, fixed | `prisma-v3.0`, `prisma-v2.5` (speech to text), `timbre-v3.0`, `timbre-v2.5` (text to speech) | [Gnani](providers/gnani.md) |
| `groq` | `https://api.groq.com/openai/v1`, fixed | `whisper-large-v3`, `whisper-large-v3-turbo` (speech to text), `canopylabs/orpheus-v1-english`, `canopylabs/orpheus-arabic-saudi` (text to speech) | [Groq](providers/groq.md) |
| `local` | none: the models run on this computer | `whisper-turbo`, `omnilingual-1b`, `parakeet-v3`, `whisper-base`, `omnilingual-300m` (speech to text), `supertonic-3`, `paradee-1.3` (text to speech) | [This computer](providers/local.md) |
| `openai` | `https://api.openai.com/v1`, fixed | `gpt-transcribe` and `gpt-live-transcribe` (speech to text only: a speech chain may not name an `openai` entry) | [OpenAI](providers/openai.md) |
| `openai_compatible` | its `base_url` | none: `stt_models` and `tts_models` name them | [OpenAI-compatible servers](providers/openai_compatible.md) |
| `sarvam` | `https://api.sarvam.ai`, fixed | `saaras:v4`, `saaras:v3` (speech to text), `bulbul:v4-flash`, `bulbul:v3` (text to speech) | [Sarvam](providers/sarvam.md) |

The Deepgram and Gemini adapters were checked against the providers on 2026-12-20, and the test
suite replays the answers recorded then. [PROVIDERS.md](../PROVIDERS.md) gives each capability's
status; Gemini refuses segments, a speaking speed, MP3 and Opus before sending. The Gnani adapter
passed its live tests against Gnani, last on 2026-12-24.
OpenAI's live tests passed on 2026-12-24, and the test suite replays the answers recorded then.
The Sarvam adapter is built from Sarvam's documentation and has not been tried with Sarvam yet.

A request may name a model of an entry directly, as `<entry>/<model>`, instead of a chain: the
models the entry serves on each side are those of its kind's manifest for that side, or those of
the side's list (see the table above). A model is served on a side only when the manifest or the
list says so: an empty list, `tts_models = []`, serves nothing on that side. Each is served by a
chain of its own with one step: the target `<entry>/<model>` with every key of the entry, in the
order of the entry's strategy, the gateway's routing sections, and `direct_deadline_ms` of `[server]`
as its deadline. Its health and latencies are its own: a key
that a chain of the file has set aside is still tried there until it fails there too. The set of
such models is fixed when the gateway starts; any other `<entry>/<model>` gets 404
`model_not_found`.

The limits of a model, such as its longest text, come from the manifest of its kind. An
`openai_compatible` entry has none, so its server is sent every request and judges it itself. See
[Limits and refusals](routing.md#limits-and-refusals).

Every kind but `openai` serves both speech to text and text to speech. A server of the kind `openai_compatible` may
offer only one of them; that shows as an error when a request is sent, not when the file is
checked.

A provider entry needs at least one credential. The one exception is the kind `local`, whose models run on
this computer: it takes no `credentials`, `base_url`, `strategy`, `passthrough`, `proxy` or `key_proxies`, and one that is
written is an error, because it would do nothing.

## Secrets

A credential is written `env:NAME` or `secret:NAME`. `NAME` is letters, digits and `_`, not
starting with a digit. With `env:NAME` the key is the value of the environment variable `NAME` of
the process that runs the gateway. With `secret:NAME` it is the key `NAME` of the secrets file.

### The secrets file

A key pasted on the web page is kept in `secrets.toml`, next to the configuration file, and the
configuration names it `secret:NAME`, so that `config.toml` can be shared or committed without
keys. The file holds one `NAME = "value"` line per key. The gateway writes it with permissions for
its owner only (mode `0600`) and, on Unix, refuses to start while anyone else may read or change it,
with the `chmod` that fixes it. On Windows its permissions are not checked. The page never shows a
key again: it shows the key's name, its last four characters (for a key of 12 or more), when it
was added, and its last test. A key turned off on the page stays in the file; delete its line by
hand to remove it.

`speakmux check-config` and `speakmux serve` read the secrets file. A `secret:NAME` the file does
not have is reported as an unset variable is.

### Changing the file from the web page

The web page changes `config.toml` in place and keeps its comments and layout. Each change is
checked as `serve` checks the file and applied without a restart, or not written at all. Before it
writes, the gateway keeps the file as it was in the folder `backups`, next to it, as
`config-NUMBER.toml`; the last 10 are kept, and Undo on the page goes back one at a time, but never
turns the [usage counts](telemetry.md) on. A change
starts from the version of the file the gateway runs: when the file was changed by hand and not
reloaded yet, the change is refused, and the page offers to reload the file first. These settings
take effect only at the next start: `listen`, `max_connections`, `header_read_timeout_ms`,
`write_timeout_ms`, `shutdown_grace_ms`, `[admin]`, `[store]` and `retention_days`.

- A key written in the file in place of a reference is refused, and the error does not repeat it.
- A `base_url` with a user name, a password, a query or a fragment is refused, because any of them
  can carry a key. The error does not repeat the URL.
- The path of a `base_url` is not treated as a secret. `speakmux check-config` prints the URL with
  its path, and it may be written to a log. Do not put a key in the path either.
- Loading a file does not look at the variables. `speakmux check-config` says whether each one is
  set, and never prints a value.
- The gateway's own keys (`[server.auth]`) are references of the same form.
- A variable that is empty or holds only spaces counts as not set.

## Chains: `[chains.<name>]`

One table per chain, with one `[[chains.<name>.steps]]` table for each step, in the order the
steps run. A chain needs at least one step.

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `kind` | None; required | `"stt"` or `"tts"` | Whether the chain serves speech to text or text to speech |
| `deadline_ms` | None; required | 1 to 86400000 (24 hours) | The time one request may take over all steps, in milliseconds |
| `display_name` | None | As for a provider entry | The name the web page shows for the chain. Requests keep using the chain's name |
| `default_voice` | None | A voice: an alias or a provider's own voice, 1 to 200 characters, not only whitespace, no control or invisible characters. Only for `"tts"` | The voice used when a request names none. Without it, a request with no `voice` is refused with 400 `invalid_request` |
| `default_language` | None | A language code (see [Language codes](#language-codes)). Only for `"tts"` | The language used when the request names none and none is found in the text |

Each step:

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `targets` | None; required | A list of at least one `provider/model`, none twice in one step | The targets that can do the step's job |
| `strategy` | `"ordered"` | `"ordered"`, `"round_robin"`, `"latency"` | The order in which the step's targets are tried |
| `deadline_ms` | The chain's `deadline_ms` | 1 to 86400000, not above the chain's | The time the step may take, in milliseconds |

A target is written `provider/model`. The part before the first `/` is the name of a provider
entry of this file. The rest is the model as the provider names it: 1 to 200 characters, without
spaces, control characters or invisible characters. A model may contain a `/` itself, as in
`groq/canopylabs/orpheus-v1-english`.

A target stands for one target per credential of its provider entry. The same target may appear in
two steps.

```toml
[providers.groq]
credentials = ["env:GROQ_KEY"]

[chains.default-tts]
kind = "tts"
deadline_ms = 30000

[[chains.default-tts.steps]]
targets = ["groq/canopylabs/orpheus-v1-english"]
deadline_ms = 10000

[[chains.default-tts.steps]]
targets = ["groq/canopylabs/orpheus-arabic-saudi"]
```

The second step sets no deadline, so it may take what is left of the chain's 30 seconds.

### A chain for each language: `[chains.<name>.languages]`

A chain of either kind may map language codes to other chains. A request whose language is known
and matches a code runs through the chain named there, and through that chain alone: if it fails,
the first chain is not tried. The code is found by the whole code first (`hi-IN`), then by its first
part (`hi`); case does not count. A language with no match runs the chain the request named.

The chain named must exist, have the same `kind`, and have no `languages` of its own, and it may not
be the chain itself. Two codes that differ only in case are refused, and so is the key `default`, in
any case: the chain itself serves every other language. An empty table is the same as none. The named chain's own `default_language` is
not looked at. Its `default_voice` is used, or the first chain's when it has none.

```toml
[providers.groq]
credentials = ["env:GROQ_KEY"]

[chains.speak]
kind = "tts"
deadline_ms = 30000
default_voice = "narrator"
default_language = "en"

[[chains.speak.steps]]
targets = ["groq/canopylabs/orpheus-v1-english"]

[chains.speak.languages]
ar = "speak-arabic"

[chains.speak-arabic]
kind = "tts"
deadline_ms = 30000

[[chains.speak-arabic.steps]]
targets = ["groq/canopylabs/orpheus-arabic-saudi"]
```

A request for Arabic speech runs through `speak-arabic`. A request in any other language, or in
none, runs through `speak`.

## Routing sections

Four sections hold the switches of routing: `[retry]`, `[fallback]`, `[health]` and `[latency]`.
Each can be written once for the whole gateway, and again for one chain as
`[chains.<name>.retry]` and so on. A chain's table replaces only the fields it writes; the others
keep the gateway's value, or the default.

The first two columns of the four tables below are checked by a test against the defaults in the
code, so they cannot go out of date.

### `[retry]`

Calling the same target again after a failure that may not happen twice.

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `enabled` | `true` | `true`, `false` | Whether a failed target is called again for the same request |
| `max_attempts` | `2` | 1 to 1000 | The most calls one target gets in one step for one request. 2 means one retry |
| `base_delay_ms` | `250` | 1 to 86400000, not above `max_delay_ms` | The longest wait before the first retry. It doubles for each further retry |
| `max_delay_ms` | `5000` | 1 to 86400000 | The longest wait before any retry. A wait the provider asks for above this is not waited for |
| `honor_retry_after` | `true` | `true`, `false` | Whether a wait the provider asked for replaces the computed one |

```toml
[retry]
max_attempts = 3
base_delay_ms = 500
```

### `[fallback]`

Moving on to the next target after a failure. Each kind of error belongs to one group, and each
group has its switch.

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `enabled` | `true` | `true`, `false` | Whether a chain tries another target after a failure at all |
| `on_auth` | `true` | `true`, `false` | Move on after a rejected key |
| `on_quota` | `true` | `true`, `false` | Move on after a quota or rate-limit error |
| `on_too_large` | `true` | `true`, `false` | Move on after the input was too large for the target: over a limit the gateway knows, or refused by the provider |
| `on_unsupported` | `true` | `true`, `false` | Move on after the target lacked a capability, a voice, a language or a format, or did not know the model or the path (status 404) |
| `on_provider_error` | `true` | `true`, `false` | Move on after a timeout, a connection failure, an error status or an answer that could not be read |

A request that the provider calls invalid (status 400 or 422) always stops the chain. It has no
switch. Status 404 is not such a request: it says that one target does not know its model or its
path, which another target may, so it belongs to `on_unsupported`.

```toml
[fallback]
on_auth = false
```

### `[health]`

Remembering recent failures and skipping what is cooling down.

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `enabled` | `true` | `true`, `false` | Whether a target that is cooling down is skipped |
| `quota_cooldown_ms` | `60000` | 1 to 86400000 | The cooldown of a key after a quota error for which the provider gave no wait |
| `auth_cooldown_ms` | `600000` | 1 to 86400000 | The cooldown of a key after the provider rejected it |
| `failure_threshold` | `3` | 1 to 1000 | How many failures in a row start a cooldown of a target |
| `failure_cooldown_ms` | `30000` | 1 to 86400000, not above `max_cooldown_ms` | The first cooldown after that many failures. It doubles on each repeat |
| `max_cooldown_ms` | `300000` | 1 to 86400000 | The longest cooldown the doubling reaches, and the longest wait taken from a provider with a quota error. It does not limit `quota_cooldown_ms` or `auth_cooldown_ms` |

```toml
[health]
failure_threshold = 5
failure_cooldown_ms = 10000
```

### `[latency]`

The numbers of the `latency` strategy. The section has no switch: it is used only where a
`strategy` is `"latency"`.

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `weight` | `0.2` | Above 0, at most 1 | The weight of the newest call in the moving average of a target's time |
| `explore_one_in` | `10` | 2 to 1000 | One request in this many tries first a target other than the fastest |

```toml
[latency]
weight = 0.3
explore_one_in = 20
```

### Overriding a section on one chain

```toml
[providers.groq]
credentials = ["env:GROQ_KEY_1", "env:GROQ_KEY_2"]

[retry]
max_attempts = 3

[chains.default-stt]
kind = "stt"
deadline_ms = 20000

[[chains.default-stt.steps]]
targets = ["groq/whisper-large-v3-turbo"]

[chains.default-stt.retry]
max_delay_ms = 2000

[chains.default-stt.fallback]
on_auth = false
```

The chain `default-stt` runs with `max_attempts = 3` from the gateway's section,
`max_delay_ms = 2000` from its own table, and the defaults for the rest of `[retry]`.

## The gateway's own settings

Eleven sections hold for the whole gateway, and `[prices]` sets prices of your own. A chain has no
table of them.

The first two columns of their tables below are checked by a test against the defaults in the
code, as those of the routing sections are.

### `[server]`

How the gateway listens and answers.

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `listen` | `"127.0.0.1:8080"` | An IP address and a port (`"0.0.0.0:8080"`, `"[::1]:8080"`), or `localhost` and a port. Port 0 lets the system choose | The address and port to listen on. `localhost` means `127.0.0.1` |
| `max_request_bytes` | `26214400` | 1024 (1 KiB) to 1073741824 (1 GiB) | The largest request body accepted, in bytes. The default is 25 MiB |
| `default_speech_format` | `"wav"` | `"wav"`, `"mp3"`, `"flac"`, `"ogg"`, `"opus"`, `"webm"`, `"m4a"`, `"pcm"` | The audio format of speech when a request names none |
| `direct_deadline_ms` | `30000` | 1 to 86400000 | The deadline of a request that names `provider/model` directly, not a chain |
| `header_read_timeout_ms` | `10000` | 1 to 86400000 | How long a client has to send the headers of a request. A connection whose request headers have not all arrived by then is closed without an answer, while the gateway runs and while it stops. The same limit is the idle timeout of a kept-alive connection between two requests, and the limit for a connection that sends nothing at all |
| `body_read_timeout_ms` | `60000` | 1 to 86400000 | How long reading the body of one request may take, from the moment the gateway starts reading it. A request whose body has not all arrived by then gets 408 `request_timeout` and its connection is closed. Raise it when large clips come over slow links |
| `write_timeout_ms` | `60000` | 1 to 86400000 | How long a write to a client may make no progress. When the operating system takes nothing more of an answer for that long, because the client does not read, the connection is closed. The time starts again whenever some of the answer is taken, so it does not limit how long a whole answer may take |
| `shutdown_grace_ms` | `10000` | 1 to 86400000 | How long requests in progress may still take once the gateway is told to stop (Ctrl+C). After that the connections left are closed and the gateway stops |
| `max_connections` | `1024` | 1 to 65535 | The most connections served at once. While that many are open the gateway accepts no other: a client that connects then waits in the operating system's listen backlog until a connection closes, and the system refuses connections once that backlog is full |
| `log_provider_messages` | `false` | `true`, `false` | Whether a provider's own error text is written to the log. It never goes into an answer. The gateway's own reason for not sending a request to a target is in the log whatever this says |

The gateway binds `listen` before it asks any provider for its voices, so an address it cannot
listen on (a port another program holds, for example) stops it at once. From then on the port
accepts connections, but the gateway serves none until every chain is built: a client that
connects while it starts waits until it is ready.

An answer is taken in steps: the operating system holds part of it, and takes more only once the
client has read a good part of that, measured at about 458 KB on Windows and 0.6 to 1.6 MB on
Linux. A client that plays speech while it downloads it reads no faster than it plays, 48 KB a
second for WAV at 24 kHz, so about 35 seconds can pass between two steps. That is why the default
of `write_timeout_ms` is 60 seconds. A lower value frees the connection of a client that has
stopped reading sooner, and can cut off one that plays long audio. Raise it for audio that plays at
fewer bytes a second.

Only the two `POST` endpoints read a request body. Any other request, `GET /health` for one, is
answered without it, and none of it is kept in memory. Its declared length still counts: once the
key check is passed, a request to any path whose `Content-Length` is over `max_request_bytes` gets
413 `input_too_large`. `GET /health`, which needs no key, does too.

A request answered before its body is read whole (401 `invalid_api_key`, 413 `input_too_large`,
408 `request_timeout`, 400 `invalid_request` for a body whose chunks are broken, or a body sent to
an endpoint that takes none) gets `Connection: close`. The gateway then reads and throws away what
still comes of the body, and closes the connection when the body ends or after one second
(`body_read_timeout_ms` when that is shorter), so that a client still sending its body can read the
answer. A client that keeps sending past that may see the connection reset instead of the answer.

On Ctrl+C the gateway takes no new connection and gives the requests in progress
`shutdown_grace_ms`; a second Ctrl+C stops it at once.

### `[server.auth]`

The keys a client sends as `Authorization: Bearer <key>`.

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `enabled` | `true` | `true`, `false` | Whether a request needs a key. `false` is allowed only while `listen` is a loopback address: any address of `127.0.0.0/8`, `::1`, or `localhost`; an IPv4 address written as IPv6, such as `[::ffff:127.0.0.1]`, counts as that IPv4 address (though not every system can listen on such an address: write `127.0.0.1` instead). `0.0.0.0` and `::` are not |
| `keys` | `[]` | A list of `env:NAME` or `secret:NAME`, none twice | The gateway's keys, each the value of an environment variable or of the secrets file, each set. Apps may also use the access keys made on the web page |

```toml
[server]
listen = "0.0.0.0:8080"

[server.auth]
keys = ["env:SPEAKMUX_GATEWAY_KEY"]
```

Apps can also get a key each on the web page, under Access keys: an access key is `smx_` and 64
hexadecimal digits, shown once when it is made and kept by the store as its SHA-256 only. Each can be
turned off, renamed or deleted, and Activity names the app of each request: an access key by its
name, a key of this table by the name of its variable. A key turned off or deleted is refused from
the next request on. The page's "Require a key from apps" writes `enabled` here, as any change from
the page is written (see [Changing the file from the web page](#changing-the-file-from-the-web-page)).
While `enabled` is `false`, access keys are not asked for.

A gateway reachable from a network always needs a key, and more: see
[Before you expose the gateway to a network](#before-you-expose-the-gateway-to-a-network). For one that only this machine can reach:

```toml
[server.auth]
enabled = false
```

### `[chunking]`

Splitting text longer than a target accepts.

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `enabled` | `true` | `true`, `false` | Whether text over a target's limit is split into pieces spoken one after another by the same target. With `false`, such text is refused for that target and the chain moves on |
| `max_pieces` | `32` | 1 to 1000 | The most pieces, a count of pieces, one target is sent for one text. Text that would need more at that target's `max_chars` is refused for that target with `input_too_large`, before any call, and the chain moves on |

The text is split at sentence ends (`.`, `!`, `?`, the dandas `।` and `॥`, and a line break),
else at whitespace, within the target's `max_chars`, and the speech of the pieces is joined. Only
WAV and PCM speech can be joined; text over the limit in another format is refused for that target.
Each piece is a call of its own: it is retried on its own, with its own `max_attempts`, and a piece
that fails counts for health and latency like any failed call. The target's answer counts once, for
the whole text: for `latency`, its time is the time of all its pieces added up, so it compares with
a target that speaks the text in one call. All pieces share the time of their step. A piece cut by
the deadline, or a piece that cannot start because the step's time is over, counts as a cut of the
whole text, with the time the target had when its first piece started, so a target too slow for
long text is set aside like one too slow for a single call. If the target gives up on a piece, the
next target is sent the whole text.

### `[streaming]`

Speech that is sent on while it is made, and live transcription: see
[Streamed speech](api.md#streamed-speech) and [Live transcription](api.md#get-v1realtime).

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `enabled` | `true` | `true`, `false` | Whether an app may ask for speech with `stream_format` and for the text of a clip with `stream`, and open a live transcription or a conversation with a voice agent. With `false`, `audio` gets the whole audio as one answer, and `sse`, `stream` and `/v1/realtime` are refused with 400 |
| `idle_timeout_ms` | `15000` | 1 to 86400000 | The longest wait for the next audio from a provider, after the first. Speech that waits longer is broken off, and so is the text of a clip. In a live transcription, the longest a provider may say nothing while someone speaks; its session then counts as broken, and the chain is asked for another |
| `max_sessions` | `20` | 1 to 1000 | The most live transcriptions and conversations at once. One more is refused with 429. They do not count toward `max_connections` |
| `max_session_seconds` | `3600` | 1 to 86400 | How long a live transcription or a conversation may last. At the end of this time its last words are sent and it is closed |
| `client_idle_seconds` | `60` | 1 to 86400 | How long one may go without audio from its app. It is then ended in the same way |

The deadline of a step covers the time to the first sound. After it only `idle_timeout_ms` applies:
there is no limit on the whole. The time an app takes to read is not counted.

For a live transcription the deadline of a step covers the time until the provider has opened its
session, also when it goes on in another one. A change of these settings applies to the next live transcription, not to one that is open.

### `[admin]`

Who may use the web page's admin API: signing in, seeing the gateway, Speak and Listen.

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `allow_remote` | `false` | `true`, `false` | With `false`, the admin API answers only requests from this computer, whatever `listen` is. With `true`, it answers other computers too, and the session cookie travels over HTTPS only, so a proxy with HTTPS must stand in front of the gateway |

With `false`, a request counts as from this computer when all of these hold. Any other gets 403
`admin_not_local`:

- The connection comes from a loopback address.
- `Host` is `localhost`, a name under `.localhost` or a loopback address, with any port. Open the page
  by one of these, not by the computer's own name.
- An `Origin` header, if there is one, names one of these too.
- The request has no header that a proxy adds: `Forwarded`, `Via`, `X-Real-IP`, any that starts with
  `X-Forwarded`, such as `X-Forwarded-For`, or a similar one of a content delivery network.

This does not catch every proxy. One on the same computer that sets `Host` to the gateway's address and
adds none of these headers, as nginx does with a bare `proxy_pass`, sends requests that look local. Do
not forward `/admin/api` through such a proxy: see
[Before you expose the gateway to a network](#before-you-expose-the-gateway-to-a-network).

### `[store]`

The file that keeps the admin password, as an Argon2id hash, and the admin's sessions.

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `path` | `"speakmux.db"` | 1 to 1024 characters without control characters | The SQLite file. A relative path starts at the folder of the configuration file, not at the current directory. It is made, with access for its owner only, when it does not exist |

### `[usage]`

The log of speech requests that the web page's **Activity** and **Usage** read, kept in the store. A
row holds the time, the route or model asked, the service and model that answered, the outcome, the
time taken, the audio seconds or characters, the language and an estimated cost. It never holds the
text, the audio, the prompt, the voice, a key or a header.

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `enabled` | `true` | `true`, `false` | Whether speech requests are logged. With `false` nothing is logged and the pages say so |
| `retention_days` | `90` | 1 to 3650 | How many days a request is kept. Older rows are removed at the start and once an hour |
| `inr_per_usd` | `92.37` | above 0, at most 10000 | The rupees to a dollar that a price in rupees, such as Gnani's, is converted at for an estimate. The default is the Reserve Bank of India's reference rate of 18 December 2026; each logged request keeps the rate it was converted at |

### `[local]`

The speech models on this computer. See [This computer](providers/local.md) for what they do and
[`speakmux model`](commands.md#speakmux-model-models-on-this-computer) for downloading one.

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `models_dir` | `"models"` | 1 to 1024 characters without control characters | The folder of the models. A relative path starts at the folder of the configuration file. It is made with the first download. Models that are in the old folder stay there: move them yourself, or download them again |
| `threads` | `0` | 0 to 256 | The threads a model runs on. `0` is half of what the computer runs at the same time, and four at most: more made the measured models little faster |
| `keep_loaded_minutes` | `10` | 0 to 1440 | How long a model stays in memory after its last request. With `0` it is let go at once, and each request loads it again, which takes seconds |

### `[billing]`

What the gateway reads of what a service billed, beside its own estimate. Only Deepgram reports the
cost of each request through its API; the other services show what they billed only on their own
sites. See [decision record 0011](adr/0011-billed-costs-and-prices.md).

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `deepgram` | `true` | `true`, `false` | Whether the cost Deepgram billed for each request is read from Deepgram, with the key that made the request. It needs the usage log (`[usage]`). Each request is read 2, 10 and 30 minutes after it ended, until Deepgram has recorded it; a key that may not read usage (Deepgram's `usage:read` scope, which the Member role and above have) keeps the estimates, and **Services** says so. Turned off, it also stops for requests whose bill is still waited for: they keep their estimates |

#### `[billing.openai]`

What OpenAI billed for speech to text, by day. OpenAI reports its costs only by day, in UTC,
through its costs API, and only to an admin key, which is not the key that makes requests. Make one
in OpenAI's dashboard under the organization's admin keys. Without this table nothing is read. See
[decision record 0012](adr/0012-openai-daily-costs.md).

```toml
[billing.openai]
admin_key = "env:OPENAI_ADMIN_KEY"
api_key_id = "key_abc123"
```

| Field | Required | Allowed | What it does |
| --- | --- | --- | --- |
| `admin_key` | Yes | `env:NAME` or `secret:NAME` | The admin key that reads the costs. It is never shown on the page or written to the log |
| `api_key_id` | No | `key_` and 1 to 64 letters and digits | The id of the API key the `openai` entry uses, as OpenAI's dashboard shows it. With it, only that key's costs count; without it, all speech to text of the organization counts, including requests that did not go through speakmux |
| `proxy` | No | The name of a [`[proxies.<name>]`](#proxies) table, or `"direct"` | The proxy the costs are read through, in place of the one of [`[network]`](#network) |

The gateway reads the last seven days a minute after it starts and then once an hour, and keeps them
in the usage log, so it needs `[usage]`. **Usage** shows each day beside the estimates of that day's
`openai` requests; the totals keep the estimates, since a day's cost cannot be matched to single
requests.

### `[prices]`

Prices of your own, one table for each `"<entry>/<model>"`, in place of the price speakmux ships,
or for a model that has none, such as one of an `openai_compatible` server. The key is a provider
entry of this file and a model, split at the first `/`, and needs quotes. The price applies to the
model on both sides, and to live transcription too, from the next request on; a request already logged
keeps its estimate. The
web page marks an estimate from such a price as your own.

```toml
[providers.deepgram]
credentials = ["env:DEEPGRAM_API_KEY"]

[providers.local]
kind = "openai_compatible"
base_url = "http://127.0.0.1:8000/v1"
credentials = ["env:LOCAL_KEY"]
stt_models = ["whisper-small"]
tts_models = ["piper-en"]

[prices."deepgram/nova-3"]
unit = "usd_per_audio_hour"
amount = 0.36
as_of = "2026-12-21"

[prices."local/whisper-small"]
unit = "usd_per_audio_hour"
amount = 0.0
as_of = "2026-12-21"

[prices."local/piper-en"]
unit = "usd_per_million_tokens"
tokens = { text_in = 0.5, audio_out = 10.0 }
as_of = "2026-12-21"
```

| Field | Required | Allowed | What it does |
| --- | --- | --- | --- |
| `unit` | Yes | `usd_per_audio_hour`, `usd_per_million_chars`, `inr_per_audio_hour`, `inr_per_million_chars`, `usd_per_million_tokens` | What the price counts, and in which currency. A price in rupees is converted at `inr_per_usd` of `[usage]` |
| `amount` | Yes, except per token | 0 to 1000000 | The price of an hour of audio or of a million characters. Refused with `usd_per_million_tokens` |
| `tokens` | With `usd_per_million_tokens` only, with at least one rate | A table of `audio_in`, `text_in`, `audio_out`, `text_out`, each 0 to 1000000 | The price of a million tokens of each kind. A kind without a rate costs nothing |
| `min_billed_seconds` | No | 1 to 3600, with a price per audio hour only | A request shorter than this is billed as this long |
| `prompt_addon` | No | 0 to 1000000, with a price per audio hour only | What an hour costs more when the request has a prompt |
| `as_of` | Yes | A date written `"YYYY-MM-DD"` | The day you read the price. The web page shows it with each estimate |

### `[proxies]`

Proxies that calls to providers may go through, one table `[proxies.<name>]` for each. A proxy is used
only where something names it: `[network]`, a provider entry or one of its keys, `[billing.openai]` or
`[metrics.otlp]`.
The web page and [`speakmux proxy`](commands.md#speakmux-proxy) write them too.
[proxies.md](proxies.md) explains them with examples, and says what a proxy can see.

```toml
[proxies.office]
url = "http://proxy.example:3128"
username = "speakmux"
password = "secret:OFFICE_PROXY_PASSWORD"
```

| Field | Required | Allowed | What it does |
| --- | --- | --- | --- |
| `url` | Yes | `http://`, `https://` or `socks5://`, a host and, if it is not the usual one, a port; no user name, password, path, query or fragment | Where the proxy is |
| `username` | No; yes with a `password` | 1 to 255 bytes without `:` and control characters, or `env:NAME` or `secret:NAME` | The user name the proxy asks for. `check-config` does not show it |
| `password` | No | `env:NAME` or `secret:NAME` | The password that goes with it |

No proxy may be named `direct`, because `proxy = "direct"` means none.

### `[network]`

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `proxy` | None | The name of a `[proxies.<name>]` table, or `"direct"` | The proxy of every call to a provider for which nothing else names one, except to a server on this computer, and of the downloads of [`speakmux model get`](commands.md#speakmux-model-models-on-this-computer). Without it, the proxy that the environment names is used, if any (`HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY`, `NO_PROXY`). See [The proxy of the environment](proxies.md#the-proxy-of-the-environment) |

### `[metrics]`

Numbers about the requests, for your own monitoring tool. [monitoring.md](monitoring.md) says how to
connect one, what the numbers are and what they never hold.

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `enabled` | `false` | `true`, `false` | Whether the gateway counts and answers `GET /metrics`. With `false` nothing is counted, there is no such path and nothing is sent, and the secrets of this section need not be set |

#### The key of `[metrics]`

| Field | Required | Allowed | What it does |
| --- | --- | --- | --- |
| `key` | No | `env:NAME` or `secret:NAME` | The key that `GET /metrics` takes, sent as `Authorization: Bearer`. Without it, only programs on this computer are answered, by the rule of [`[admin]`](#admin) with `allow_remote = false`. It opens nothing else, and an app's key does not open `/metrics`. Set it when a proxy on this computer passes this path on: its requests can look like those of this computer |

#### `[metrics.otlp]`

Where the numbers are sent over OpenTelemetry. Without this table nothing is sent.

| Field | Required | Allowed | What it does |
| --- | --- | --- | --- |
| `endpoint` | Yes | An `http://` or `https://` URL with a host, and no user name, password, query or fragment | The collector or service. `/v1/metrics` is added unless the address ends with it |
| `headers` | No | A table from the names of headers to `env:NAME` or `secret:NAME` | Headers of each sending, such as the key of a hosted service. The whole value of a header is one secret, for `Authorization` too: `Bearer` and the key |
| `interval_seconds` | No, 60 | 5 to 3600 | How often the numbers are sent |
| `temporality` | No, `"cumulative"` | `"cumulative"`, `"delta"` | Whether a count is sent as its total or as what was added since the last sending that arrived |
| `proxy` | No | The name of a [`[proxies.<name>]`](#proxies) table, or `"direct"` | The proxy the numbers are sent through, in place of the one of [`[network]`](#network) |

### `[telemetry]`

Whether the gateway tells the speakmux project once a week that it is in use. It is off unless you turn it on.
[telemetry.md](telemetry.md) lists everything that is sent.

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `enabled` | `false` | `true`, `false` | Whether one report a week is sent. It needs the [usage log](#usage), kept for at least 14 days. `DO_NOT_TRACK=1` in the environment of the gateway keeps it off |

## Voices and languages

Two sections hold the settings for voices and languages. Like the sections above they hold for the
whole gateway. A chain has no table of them, apart from the keys in
[Chains](#chains-chainsname).

The first two columns of the two tables below are checked by a test against the defaults in the
code, as those of the routing sections are.

### `[voices]`

Voice aliases. An alias is a name that stands for one voice of each target.

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `enabled` | `true` | `true`, `false` | Whether a voice that is the name of an alias is replaced by the alias's voice for the target. With `false` no name is an alias: every voice, and every `default_voice`, is passed on as written. The aliases are checked all the same |

### `[voices.aliases.<name>]`

One table per alias. The name follows the rule for names of chains: lowercase letters, digits, `-` and
`_`. A voice is matched to an alias by its exact name, so `Alloy` is not the alias `alloy`. The table has at least one key,
and each key is a provider entry of this file (`my_server`) or a `provider/model`
(`groq/canopylabs/orpheus-v1-english`), split at the first `/`. Whether the model exists is not
checked. When both are written, the `provider/model` wins.

Each value is a voice, or a table with a `default` voice and one voice for each language code
(see [Language codes](#language-codes)):

```toml
[providers.groq]
credentials = ["env:GROQ_KEY"]

[providers.my_server]
kind = "openai_compatible"
base_url = "http://127.0.0.1:8000/v1"
credentials = ["env:MY_SERVER_KEY"]
tts_models = ["piper-en"]

[voices.aliases.narrator]
"groq/canopylabs/orpheus-v1-english" = "troy"
"groq/canopylabs/orpheus-arabic-saudi" = "abdullah"
my_server = { default = "anna", hi = "asha" }
```

- A voice has 1 to 200 characters, at least one that is not whitespace, and no control or invisible
  characters.
- `default` is required, and it is a key of its own, not a language.
- The voice for a language is that of the key equal to the whole code of the request's language, else
  of the key equal to its first part, else `default`. Case does not count. Two keys that differ only
  in case are refused.
- An alias is looked up before a provider's own voice of the same name, so `alloy` can be an alias and
  a client written for OpenAI works unchanged. The name of an alias is never sent to a provider.
- A target that the alias has no key for is refused before a call, as an unknown voice is, and the
  chain moves on if `on_unsupported` of `[fallback]` is on, as for an unknown voice.
- A name that is no alias is passed on as written.
- Every alias is checked while `enabled` is `false`.

### `[voices.display_names]`

The name the web page shows for an alias, by the alias's name. The file and requests keep using the
alias's name. Each key is the name of an alias of `[voices.aliases]`, and each value follows the rule
for a provider entry's `display_name`. It is a table of its own, not a field of the alias, because
every key of an alias's table is a provider entry.

```toml
[providers.groq]
credentials = ["env:GROQ_KEY"]

[voices.aliases.narrator]
"groq/canopylabs/orpheus-v1-english" = "troy"

[voices.display_names]
narrator = "Narrator"
```

### `[language]`

Finding the language of a text to speak, and holding a model to the languages it lists.

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `detect` | `true` | `true`, `false` | Whether the language of a text to speak is found from its script. With `false`, the `language` of a request, `default_language` and `languages` of a chain still work |
| `enforce` | `true` | `true`, `false` | Whether a target whose model lists its languages is refused when the language of the request is known and not in the list. Only the first parts of two codes are compared, without regard to case: a model that lists `en` accepts `en-GB`, and a model that lists `en-GB` accepts `en-US`. The chain moves on if `on_unsupported` of `[fallback]` is on. A model with no list, or an empty one, is not checked |
| `min_share_percent` | `20` | 1 to 100 | The least share of the letters of the text that one script needs for the text to count as written in it. A low share keeps a Hindi text with English product names Hindi |

The language of a request is the first of these that gives one: the `language` of the request; for
speech, the language of the script found in the text; the chain's `default_language`; none.

### `[language.scripts]`

The scripts that detection looks for, each with the language it stands for. By default these are known:

```toml
[language.scripts]
armenian = "hy"
bengali = "bn"
devanagari = "hi"
ethiopic = "am"
georgian = "ka"
greek = "el"
gujarati = "gu"
gurmukhi = "pa"
han = "zh"
hangul = "ko"
hebrew = "he"
kana = "ja"
kannada = "kn"
khmer = "km"
lao = "lo"
malayalam = "ml"
myanmar = "my"
odia = "or"
sinhala = "si"
tamil = "ta"
telugu = "te"
thai = "th"
```

Two more can be named, `arabic` and `cyrillic`. They stand for nothing by default, because each writes several
languages with many speakers, such as Arabic, Persian and Urdu, or Russian and Ukrainian. When your texts are in one
of those, name it. Latin letters are not looked for: they say nothing about the language.

A table written in the file replaces this one. Written empty, no script is known. Of the scripts in
the table, the one with the most letters wins if it reaches `min_share_percent` of all the letters
of the text. Japanese is written in kana and Han together, so a text with both is taken as Japanese.

A script is not a language: Marathi and Nepali are written in Devanagari too, and Hindi
written in Latin letters is not found. When a text comes out as another language, or is refused with
`unsupported_language`, send its `language` with the request, or change the table.

```toml
[language]
min_share_percent = 30

[language.scripts]
devanagari = "hi"
arabic = "ar"
```

### Language codes

A language code is parts joined by a single `-`, at most 35 characters in all. The first part is 2
to 8 letters. Each later part is 1 to 8 letters or digits. `hi`, `hi-IN` and `zh-Hans-CN` are codes;
`h`, `hi_IN`, `hi-` and `-hi` are not. A file with another code does not load. A code keeps the case
it is written in, and codes are compared without regard to case.

## Voice agents: `[agents.<name>]`

A voice agent holds a spoken conversation. It turns what a person says into text, gives it to a language model
you choose, and speaks the answer. Apps reach it at
[`/v1/realtime?model=<name>`](api.md#a-conversation-with-a-voice-agent), and **Talk** on the web page tries it.

```toml
[providers.groq]
credentials = ["env:GROQ_API_KEY"]

[agents.assistant]
listen = "groq/whisper-large-v3"
speak = "groq/canopylabs/orpheus-v1-english"
voice = "troy"
instructions = "You help the visitors of a museum."

[agents.assistant.llm]
base_url = "http://localhost:11434/v1"
model = "llama3.2"
```

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `listen` | Required | A chain of speech to text, or a `provider/model` | What hears the person. The first words of the answer come sooner with one that transcribes live |
| `speak` | Required | A chain of text to speech, or a `provider/model` | What speaks the answer |
| `voice` | The `default_voice` of the chain | A voice, or a name of `[voices.aliases]` | The agent's voice. Needed unless `speak` is a chain with a `default_voice` |
| `language` | None | A language code | The language of the conversation, for both sides |
| `instructions` | None | Up to 16000 characters | What the language model is told about its task. The gateway adds that its answer is spoken |

`[agents.<name>.llm]` is the language model. It can be any program or service with the chat completions API of
OpenAI, such as Ollama or LM Studio on your computer, OpenAI, Groq or OpenRouter:

| Field | Default | Allowed | What it does |
| --- | --- | --- | --- |
| `base_url` | Required | An `http` or `https` address | Where it is. The gateway adds `/chat/completions` |
| `model` | Required | A model of it | The model that answers |
| `key` | None | `"env:NAME"` | The variable that holds its key. A program on your computer needs none |
| `proxy` | As `[network]` says | A name of `[proxies]`, or `"none"` | The proxy it is reached through |

- An agent has a name of its own: no chain may have the same.
- What people say to an agent goes to its language model as text, with the conversation so far. Choose one that
  you trust with it.
- Choose a small, fast model. A person waits for its first sentence. One that writes its thinking into the
  answer would say that aloud.
- The gateway keeps no conversation after its session, and counts no tokens or cost of the language model.
- The web page does not change agents yet. Write them in the file.

The reasons are in [decision record 0021](adr/0021-voice-agents.md).

## Before you expose the gateway to a network

By default the gateway listens on `127.0.0.1`, and only programs on the same machine reach it. Before
you set `listen` to another address:

1. **Put a reverse proxy in front of it**, and let only the proxy reach the gateway: keep `listen` on
   the loopback address when the proxy runs on the same machine, or use a firewall. The gateway has
   two gaps that the proxy must close:
   - It speaks HTTP without TLS. Without the proxy, keys, audio and text cross the network in clear.
   - It has no limit for one address. A client without a key can hold connections, by connecting
     again each time it is closed or by sending a small request such as `GET /health` every few
     seconds. Enough of them use up `max_connections`, and no one else is served. Set a limit on the
     connections and the requests of each address in the proxy.
2. **Decide who may reach the admin API through the proxy.** Whoever reaches `/admin/api` can try the
   admin password.
   - **No one:** leave `allow_remote` off and forward only `/v1` and `/health`, or block `/admin/api` in
     the proxy. Do not count on `allow_remote = false` alone: the gateway refuses the requests it can
     tell came through a proxy, and a proxy can be set up so that it cannot tell (see
     [`[admin]`](#admin)). To use the page from another computer all the same, open an SSH tunnel,
     such as `ssh -L 8080:127.0.0.1:8080 server`, and then `http://127.0.0.1:8080` in the browser.
   - **Other computers too:** set `allow_remote = true`, serve the page over HTTPS only, and let the proxy
     pass `Host` on unchanged. All clients of a proxy have one address for the gateway, the proxy's,
     because the gateway does not trust `X-Forwarded-For`, which any client can write. So they share the
     wait after failed sign-ins (see [The admin API](api.md#the-admin-api)), and someone who fails on
     purpose can slow down your own sign-in. Limit the requests of each address to `/admin/api` in the
     proxy, or let only the addresses you use reach it.
   **With `[metrics]` on,** the same goes for `/metrics`, and nothing asks for a password there: set its
   [`key`](#the-key-of-metrics), or do not forward it.
3. **Use long, random gateway keys**, one for each client, so that you can take one away without
   changing the others. Removing a key takes a restart. Every key may use every model: there are no
   rights and no quota for a key.
4. **Set limits with your providers.** Each request spends your quota or your money. The gateway does
   not count what a client uses.
5. **Keep `max_request_bytes` as low as your clips allow.** The body of a request is held in memory, so
   the bodies of forms can take about `max_connections` times that size, and more while a form is read.
   The JSON body of a speech request is not made into a tree of values: the gateway keeps the few fields
   it reads and skips the rest as it reads it, so a long list of small objects or numbers no longer
   takes many times the size of its body. It still takes several times that size. Bodies of 5 MiB were
   measured in many shapes (lists, deeply nested lists and objects, one long text to speak, a long text
   in a field the gateway does not read, a long `language` or `voice`, a long member name, with and without escapes such as `\n`),
   each sent in one piece and in pieces of about 10 KB. The worst took about 6 times the size of the
   body: a long member name with escapes, sent in pieces. A long text to speak that is spoken took 5
   times, and every other shape less. With the default of 25 MiB that is about 150 MiB for one such
   request, and with `max_connections` clients doing it at once, `max_connections` times that. Clients
   without a key cannot use this: their bodies are not kept. Finding the language of a text to speak reads
   the whole text once, so its time grows with the length of the text: 25 MiB of Hindi text took
   about a tenth of a second in a release build when it was measured, and Latin text less. That
   time is spent on one of the server's worker threads, which answers no other request meanwhile;
   a lower `max_request_bytes` bounds it too.
6. **Leave `log_provider_messages` off** unless you are looking for a fault. A provider's own text may
   name your accounts.

7. **Allow enough open files.** Each connection is an open file, and so is each call to a provider. A
   system that allows a process fewer than `max_connections`, such as macOS with its default of 256, runs
   out of files before the gateway reaches its own limit. The gateway then logs that a connection could
   not be accepted, waits a second and tries again, and calls to providers can fail. Raise the limit of
   the process (`ulimit -n`), or lower `max_connections`.
8. **Give it time to stop.** Ctrl+C, `speakmux stop` and the signal `SIGTERM`, which `systemctl stop` and
   `docker stop` send, all let requests in progress finish within `shutdown_grace_ms`. Docker ends a
   container after 10 seconds on its own, which is also the default of `shutdown_grace_ms`: give it a
   little more with `docker stop --time 15`.

What a client without a key can fill is bounded: the request line and the headers of a request may have
64 KiB together, for each of `max_connections` connections. A request with more gets a bare 431 and its
connection is closed. This limit has no setting. It leaves room for a long `Authorization` header, and it
does not apply to bodies.

With authentication off, the gateway refuses to start on an address that is not a loopback address.
A proxy on the same machine makes such a gateway reachable all the same, so turn authentication on
when you use one.

This is a server for nginx that keeps the admin API to this computer. It forwards `/v1` and `/health`
and nothing else, so the web page is not served either:

```nginx
server {
    listen 443 ssl;
    server_name voice.example.com;
    # ssl_certificate and ssl_certificate_key go here.

    # At least max_request_bytes of [server]; the default of nginx is 1 MB.
    client_max_body_size 25m;

    location /v1/ {
        proxy_pass http://127.0.0.1:8080;
        proxy_set_header Host $http_host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_buffering off;
    }

    location = /health {
        proxy_pass http://127.0.0.1:8080;
        proxy_set_header Host $http_host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    }

    location / {
        return 404;
    }
}
```

`X-Forwarded-For` tells the gateway that a request came through a proxy. If `/admin/api` is forwarded by
mistake later, the gateway then still refuses it while `allow_remote` is off.

## Checking a file

`speakmux check-config` reads a file, checks it and prints what it will do. Without `--config` it
reads `config.toml` in the home folder. From a checkout of the repository:

```sh
cargo run -p speakmux -- check-config --config crates/speakmux/tests/fixtures/check_config/valid.toml
```

The report starts like this. It was printed with `SPEAKMUX_CHECK_FIXTURE_KEY_1` and the gateway
key's variable, `SPEAKMUX_CHECK_FIXTURE_GATEWAY_KEY`, set.

```text
Providers (2)

  groq
    kind = "groq"
    display_name = "Groq"
    strategy = "round_robin"
    credentials (2):
      env:SPEAKMUX_CHECK_FIXTURE_KEY_1 is set
      env:SPEAKMUX_CHECK_FIXTURE_KEY_2 is not set
    direct models (4):
      groq/whisper-large-v3 (stt)
      groq/whisper-large-v3-turbo (stt)
      groq/canopylabs/orpheus-v1-english (tts)
      groq/canopylabs/orpheus-arabic-saudi (tts)

  local
    kind = "openai_compatible"
    base_url = "http://127.0.0.1:8000/v1"
    strategy = "ordered"
    credentials (1):
      env:SPEAKMUX_CHECK_FIXTURE_KEY_3 is not set
    stt_models (1):
      whisper-small
    tts_models (1):
      piper-en
    direct models (2):
      local/whisper-small (stt)
      local/piper-en (tts)

Chains (2)

  Marks on a value:
    no mark              the value is the default
    (default N)          the value is not the default, which is N; alone, it is set in the gateway's section
    (set on this chain)  the chain's own table sets the value
    (gateway N)          the gateway's section says N and the chain sets another value

  default-stt
    kind = "stt"
    display_name = "Everyday listening"
    deadline_ms = 20000
    step 1
      strategy = "latency"
      deadline_ms = 8000
      targets (2):
        groq/whisper-large-v3-turbo: 2 keys (env:SPEAKMUX_CHECK_FIXTURE_KEY_1, env:SPEAKMUX_CHECK_FIXTURE_KEY_2)
        local/whisper-small: 1 key (env:SPEAKMUX_CHECK_FIXTURE_KEY_3)
    step 2
      strategy = "ordered"
      deadline_ms = 20000  (the chain's deadline; the step sets none)
      targets (1):
        local/whisper-small: 1 key (env:SPEAKMUX_CHECK_FIXTURE_KEY_3)
    [retry]
      enabled = true
      max_attempts = 3  (default 2)
      base_delay_ms = 250
      max_delay_ms = 5000
      honor_retry_after = true
```

What the report shows:

- Provider entries and chains are listed by name, in sorted order, not in the order of the file.
  The steps of a chain keep the order of the file.
- For each provider entry: its kind, base URL and strategy, each credential by the name of its
  variable, with whether the variable is set where the command runs, the lists `stt_models` and
  `tts_models` as written, and under "direct models" each `entry/model` a request may name instead
  of a chain, with the sides it serves.
- For each chain: its kind and deadline, each step with its strategy, its time and the keys each
  target is tried with, and then the value every field of the four routing sections has for this
  chain.
- A mark on a value says where it comes from, as the lines under "Marks on a value" explain.
- A section that is switched off is marked `(disabled: its other fields are not used)`, and
  `[latency]` is marked as not used when no strategy of the chain is `"latency"`.
- For a chain of text to speech, its `default_voice` and `default_language`, and for a chain of
  either kind, its `languages` with the chain each language names, as far as the chain sets them.
- Under "Gateway settings": every field of `[server]`, `[server.auth]`, `[chunking]`,
  `[streaming]`, `[admin]`, `[store]`, `[usage]` and `[local]`, marked
  `(default N)` where it is not the default, and each gateway key by the name of its variable,
  with whether the variable is set.
- Under `[proxies]`: each proxy with its address and whether its password is set; a user name written
  in the file is not shown. Under `[network]`: the proxy of the gateway, or, when none is named, which
  variables of the environment name one.
- Then `[voices]` and `[language]`, marked the same way. Under `[voices]` each alias is listed by
  name, with, for each key, its default voice and its voices for languages. An alias is listed when
  `[voices]` is switched off too, and the heading says it is not used. Under `[language]` each
  script is listed with its language; when the table differs from the default one, the default one
  is shown beside the heading. With `detect = false` the heading of `[language]` says that
  `min_share_percent` and the scripts are not used.
- The names of provider entries and chains are printed as written, wherever they stand, because the
  report must name them: a key written as the name of such a table is printed too. An alias name or
  a voice that may be a secret is not printed, and the line says so in its place. An alias name is
  printed when it has at most 32 characters. A voice is printed when it looks like `troy`,
  `en-US-AvaNeural` or `Jenny Neural`: up to four words of letters, digits, `-`, `_`, `.` and `:`,
  with one space between words, no run of more than 20 letters and digits, and no start of a known
  key. This is a guess from the shape of the text: a random key made of short runs joined by `-` or
  `_` is printed all the same, and a real voice with a long word, such as
  `en-US-AvaMultilingualNeural`, is not. A chain's `default_voice` that is an alias follows the rule
  for an alias name. A language code is printed as written, because the file is checked for its
  form.
- A line that starts with "Warning:" for each target of a chain whose model the manifest of its
  provider's kind does not list for the chain's kind. The name may be mistyped, or the provider may have
  a model the manifest does not know. It is not an error: the gateway calls the provider with that model,
  and knows no limits of it. A kind that lists no models, `openai_compatible`, gives no warning.
- A "Warning:" line for a proxy whose password crosses the network unencrypted, and for a provider at an
  `http://` address that is reached through a proxy, which can then read its key and the speech.
- A "Warning:" line for each of these likely mistakes. None of them is an error, and none changes
  the exit code:
  - A chain's `default_voice` is an alias that has no voice for one of its targets. The line names
    the chain and the target. A chain of its `languages` that has no `default_voice` of its own is
    spoken with this one, so its targets are checked too. A `default_voice` that is no alias is
    taken for a voice of the provider and is not checked. While `[voices]` is switched off no alias
    is checked; a `default_voice` that names an alias is warned of instead, because a request with
    no `voice` then sends that name to the providers as a voice.
  - A chain named in the `languages` of another chain, whose models all list languages and none of
    them fits the language it is named for. The chain would refuse every request in that language.
  - The same for a chain's own `default_language`, when its `languages` name no chain for that
    language.
  - These two are not made while `enforce` of `[language]` is off, and not for a model whose
    manifest lists no languages, such as the transcription models of Groq.
  - One chain with a `default_voice` beside a chain of its `languages` without one, or the other
    way round, is allowed and has no warning.
- The line after that lists the variables that are not set. When `serve` would need any of them,
  a last line says it will refuse to start, and for how many gateway keys and credentials.

`check-config` calls no provider. `speakmux serve` does: at the start it asks each provider for the
voices of every model that a chain or a model named directly uses. For each voice that an alias
names for such a target and the list lacks, it logs one warning line, with the alias, the voice
and the target, once however many chains, steps or keys hold the target. For a target of a chain,
the voices of the alias are those of its key for the model, else those of its key for the provider
entry, as a request gets them. A model named directly is checked only against a key that names
that model: a key for the provider entry is meant for the models of the chains, and is not held
against every model the entry serves. A target whose list is empty, or could not be had, is not
checked. The start goes on: the target refuses a request that is asked for that voice. The provider
entry is named as written; an alias name or a voice that may be a secret is hidden by the same
rules as in the report.

A credential or a gateway key whose variable is not set is reported and is not an error: the file
may be checked on another machine than the one that will run the gateway. The report of the file
above, with only `SPEAKMUX_CHECK_FIXTURE_KEY_1` and the gateway key's variable set, ends:

```text
Environment variables not set (2 of 4): SPEAKMUX_CHECK_FIXTURE_KEY_2, SPEAKMUX_CHECK_FIXTURE_KEY_3
`serve` will refuse to start while the variables of 2 gateway keys and credentials are not set.
```

While authentication is on, a file that lists no gateway key is not an error: the report notes that
an app is served only with an access key made on the web page.

A file with problems prints no report. Every problem goes to standard error, one per line, as
`file:line:column: message`:

```sh
cargo run -p speakmux -- check-config --config crates/speakmux/tests/fixtures/check_config/two_errors.toml
```

```text
crates/speakmux/tests/fixtures/check_config/two_errors.toml:5:16: `max_attempts` must be a whole number from 1 to 1000
crates/speakmux/tests/fixtures/check_config/two_errors.toml:9:15: `deadline_ms` must be a whole number of milliseconds from 1 to 86400000 (24 hours)
```

Problems of values are all reported in one run. Text that is not valid TOML, an unknown key and a
value of the wrong type each end the reading where they are found, so one of those comes alone.

The command also checks what loading alone cannot: that a provider's `kind` is one the registry
has, that `base_url` is there or absent as the kind needs, that each model in `stt_models` and
`tts_models` is one the kind's manifest lists for that side (for a kind that lists its models), and
that every target of a chain names a provider that serves the chain's kind. A model is repeated in
a message only when each of its parts is an ordinary short name, because anything else may be a
key written in the wrong place.

| Exit code | Meaning |
| --- | --- |
| 0 | The file is valid and the report was printed |
| 1 | The file has a problem, does not exist, is a directory or cannot be read |
| 2 | The command line is wrong |

The command's own help lists the same:

```sh
cargo run -p speakmux -- check-config --help
```
