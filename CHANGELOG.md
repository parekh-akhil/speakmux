# Changelog

All notable changes to this project are recorded in this file.

The format is based on [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and this
project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

There is no release yet. The gateway runs from source and has four providers: Groq, Deepgram, Gemini
and Gnani, each run live against the provider itself. The web page has Speak, Listen, Activity, Usage,
Services, Routes, Access keys and Health check, and changes services, keys and routes without a
restart.

### Added

- The models of this computer on the Services page: what each is good at, its size and licence, **Download**
  with how far it is, **Stop** and **Remove**. `speakmux setup` offers to download one, and makes routes only
  from models that are here.
- Text to speech on this computer: `local/supertonic-3`, in ten voices, for English and Hindi. It gives WAV
  and PCM, takes a `speed` of 0.7 to 2.0, and speaks a long text a few sentences at a time, each given as
  soon as it is made when the answer is streamed. Gujarati is refused, so a route goes on. See
  `docs/providers/local.md`.
- Speech to text on this computer, with no key and no network: the provider `local`, with Whisper
  large-v3-turbo and base and Meta's Omnilingual 1B and 300M. It needs a program built with
  `local-speech` and a model that `speakmux model get` downloaded. Each model runs in a process of its own,
  one request at a time, and is let go after ten minutes: `threads` and `keep_loaded_minutes` of `[local]`
  change that. A recording of up to two hours in WAV, MP3, FLAC or Ogg Vorbis is cut at quiet moments.
  `speakmux provider add local` adds it, and so does the Services page. `GET /admin/api/kinds` says as
  `needs_key` whether a kind needs a key, and `add_service` needs none for this one. See
  `docs/providers/local.md`.
- `speakmux model list`, `get` and `remove`: five speech models for this computer, for English, Hindi,
  Gujarati and about 100 other languages. A model is downloaded only after a yes to its licence, goes on
  where it stopped, and is compared with the SHA-256 speakmux knows. The
  setting `models_dir` of the new `[local]` names their folder. The admin API has `GET
  /admin/api/local-models`, `POST /admin/api/local-models/{name}/download` and `DELETE
  /admin/api/local-models/{name}`. See `docs/commands.md`.
- The feature `local-speech`, which links the speech library sherpa-onnx into the program, and
  `cargo xtask local-engine`, which fetches the library and compares its checksum. `speakmux --version` says whether a build has it. On Windows the program now needs no Visual C++
  runtime.
- Decision record 0016: speech models on this computer. It is accepted.
- A live transcription goes on when a provider's session breaks or gets close to its limit (10 minutes
  for Gemini, 15 for Gnani, 60 for OpenAI). The gateway opens another session, with the same target or
  the next in the chain, and sends it the audio whose words are not complete. `max_session_seconds` is
  now 3600 by default. A session that moves to another target has a row in the usage log for each.
- Live transcription with OpenAI's `gpt-live-transcribe`. Only the app ends its phrases, because the model
  finds no pauses; a session that names `server_vad` is refused by it, so a chain moves on. It is
  built from OpenAI's documentation and has not been tried with OpenAI itself yet.
- `stream` of `POST /v1/audio/transcriptions`: OpenAI's events `transcript.text.delta` and
  `transcript.text.done`. `gpt-transcribe` sends the words while it finds them; from the other providers
  the whole text is one event. A request that already sent `stream=true`, which was ignored, now gets events.
- Live transcription: `GET /v1/realtime?intent=transcription` is a WebSocket with the messages of
  OpenAI's Realtime API. An app sends audio while someone speaks and gets the words back as they are
  said, with an event of speakmux's own, `speakmux.transcript.partial`, for words that may still change.
  A chain falls back until a provider has opened a session. It is built for Deepgram's `nova-3`,
  Gemini's `gemini-transcribe-live-1` and Gnani's two Prisma models, whose live
  tests passed on 2026-12-24. A provider that says nothing while someone speaks for `idle_timeout_ms` counts
  as failed. `[streaming]` has `max_sessions`,
  `max_session_seconds` and `client_idle_seconds`. Three error codes are new: `forbidden_origin`,
  `too_many_sessions` and `session_expired`.
- The usage log marks live transcriptions (`live`, also in the CSV export) and prices them with a
  model's streaming price. The store's tables move to version 10 at the next start, and an older
  speakmux then refuses the file.
- Live transcription on the web page. **Listen** has **Live**: the words appear while you speak, from up
  to three services side by side, with the time to the first words and the running cost. **Activity**
  marks a live transcription and gives the time to its first words, and **Services** marks the models
  that hear live speech, from the new field `live` of `GET /admin/api/services` and
  `GET /admin/api/routes`.
- `scripts/e2e/live.py`: checks live transcription through a running gateway, with nothing to install.
- `clips` for the models of `GET /admin/api/services` and the routes of `GET /admin/api/routes`: whether
  a finished recording can be sent there. **Listen** does not offer a model that only hears live speech.
- The capabilities `stt.live` and `stt.live_partials` in every provider manifest.
- Decision record 0014: live transcription. It is accepted.
- `speakmux models`, `voices`, `say`, `transcribe` and `usage`: what an app can name, a text spoken into a
  file, a clip written down, and what was used and what it cost, from the terminal. See
  `docs/commands.md`.
- `speakmux setup`: a guided first use, from a provider's key to a running gateway with the routes
  `default-stt` and `default-tts` and a key for your app; `--yes` does it from a script. `speakmux` alone
  says what to do next. The README's quick start is now built on it. The admin API has a new change,
  `add_route`. See `docs/commands.md`.
- `speakmux provider add`, `list`, `test`, `remove` and `import-keys`, and `speakmux key create`, `list`
  and `remove`: providers and app keys from the terminal, with the gateway running or stopped. A key is
  typed hidden, piped or read from a variable, never an argument, and is tested before it is saved. The
  admin API has a new change, `import_key`. See `docs/commands.md`.
- `speakmux start`, `speakmux restart`, `speakmux logs` and `speakmux autostart on` and `off`: the gateway
  in the background, on a systemd user service, a launchd agent or a hidden Windows process, with a log
  file for each day and a start at sign-in when you ask for it. A second program, `speakmuxw`, starts it
  at sign-in on Windows without a window. Settings that name environment variables are refused there. See
  `docs/commands.md`.
- `speakmux status`, `speakmux stop` and `speakmux web`: whether the gateway runs, where and whether
  anything is wrong; an orderly stop from any terminal, or an immediate one with `--force`; and the web
  page, or a new setup link while no password is set. See `docs/commands.md`.
- Help at every level: `help` after any command, examples in each help, and the right help after a
  command that is wrong or unfinished.
- A second `serve` with the same settings file is refused, and says where the first one listens.
- Decision record 0015: the commands and the running gateway. It is accepted.
- Outbound proxies: `[proxies.<name>]` in `config.toml` describes an HTTP, HTTPS or SOCKS5 proxy, with a
  password from the secrets file or a variable. `[network] proxy` sends every call to a provider through
  it, and `proxy` and `key_proxies` of a provider entry choose another, or none, for the entry or one key.
  A proxy that fails is named as the cause and is never gone around. `check-config` shows the proxies,
  says when a proxy of the environment is used, as it always was, and warns of what a proxy can read. See
  `docs/proxies.md`.
- Proxies on the web page and in the commands. **Proxies** on Services adds, changes and removes them and
  chooses what every service is called through; a service or a key can have another way. `speakmux proxy
  add`, `list`, `use` and `remove` do the same, and `speakmux provider add --proxy` tests and adds a key
  through one. The admin API has `GET /admin/api/proxies` and seven new changes. See `docs/api.md`.
- Pass-through: `/passthrough/{provider}/...` is a provider's own API with a gateway key in place of the
  provider's. It is off until `passthrough` of a provider entry is `"speech"`, for its speech endpoints and
  list of models, or `"all"`, and a key of `[server.auth]` may then use it. `check-config` shows it and warns
  of what it opens. The log and a table of the usage log keep the calls without query, header or body. The
  store's tables move to version 11 at the next start, and an older speakmux then refuses the file. New error
  code: `passthrough_not_allowed`. See `docs/api.md`.
- Pass-through on the web page and in the commands. **Pass-through** on a service chooses what apps reach,
  and **May use pass-through** gives an app's key leave. `speakmux provider passthrough` and `speakmux key
  passthrough` do the same. **Usage** and `speakmux usage` count these calls apart, with no cost. The admin
  API has a new change, `service_passthrough`, and new fields in three answers. See
  `docs/pass-through.md`.
- Decision record 0017: outbound proxies, and pass-through of a provider's own API.
- Streamed speech: `stream_format` of `POST /v1/audio/speech` takes `audio` and `sse`, OpenAI's two
  forms. The answer starts at the first sound, a chain falls back until then, and speech that breaks
  off never looks complete. `X-Speakmux-Streamed` says how the audio comes. Deepgram,
  Gemini and Gnani send it while they make it, from Gnani all but Opus and from Gemini at 24000 Hz
  only; that passed its live test for all three on 2026-12-24. From the other providers a
  short text comes when it is finished and a long one piece by piece. `[streaming]` has the switch and the longest silence. An app that already sent
  `stream_format: "audio"` now gets a stream without a `Content-Length`.
- The usage log keeps how an answer was streamed and the time to its first sound (`streamed` and
  `first_ms`, also in the CSV export), and two outcomes: `stream_broken` and `client_closed`. The
  store's tables move to version 8 at the next start, and an older speakmux then refuses the file.
- Decision record 0013: speech sent on while it is made. It is accepted.
- Streamed speech on the web page. **Speak** has **Play as it arrives**, which plays from the first
  sound and says how long that and the whole answer took. **Activity** marks a streamed answer, gives
  the time to its first sound, and says when an app left early or a service stopped part-way.
  **Services** marks the models that send speech while they make it, from the new field `streams` of
  `GET /admin/api/services`: today those of Deepgram, Gemini and Gnani.
- The provider kind `gnani`: Prisma for speech to text and Timbre for speech, over Gnani's Vachana
  REST API, in ten Indian languages, priced in rupees. Its live tests passed, last on 2026-12-24,
  with their answers recorded and replayed, and the owner stated that day that the run through the
  gateway passed. See `docs/providers/gnani.md`.
- OpenAI as a service of its own, the kind `openai`: speech to text with `gpt-transcribe`, its
  language hint sent as a list and the language it found read back. Segments and word timings are
  refused before sending, and so is speech: OpenAI shuts its speech endpoint down on 2027-01-06.
  Its live tests passed on 2026-12-24, and the test suite replays the answers recorded then. See
  `docs/providers/openai.md`.
- What OpenAI billed, by day. With an admin key in `[billing.openai]`, the gateway reads OpenAI's
  costs API once an hour for the last seven days, counts only speech to text (and only one API
  key's, with `api_key_id`), and **Usage** shows each day in UTC beside that day's estimates.
  `GET /admin/api/usage` gains `openai_billed`. Not yet read from OpenAI with an admin key. The
  store's tables move to version 9 at the next start.
- The OpenAI-compatible adapter reads the `usage` of an answer: the tokens a provider billed, and
  the seconds when the answer gives no duration.
- What Deepgram billed for each request, read from Deepgram with the key that made it 2, 10 and 30
  minutes after the request, and shown beside the estimate on **Activity**, **Usage**, **Services**
  and in the CSV export (`price_from`, `billed_usd`, `billed`). The key needs Deepgram's
  `usage:read` scope. `[billing] deepgram = false` turns it off. Not yet checked against Deepgram
  itself: see `KNOWN_ISSUES.md`. The store's tables move to version 7 at the next start, and an
  older speakmux then refuses the file.
- `[prices]` in `config.toml`: a price of your own for any model of a service, in place of the one
  speakmux ships. Removing a service on **Services** removes its prices too.
- Decision record 0011: what providers billed, and prices of the owner's own. It is accepted.
- The gateway refuses to start with a chain whose target's service lacks the chain's side, as
  `speakmux check-config` already reported.
- The models each key can use. Testing a key on **Services** also reads the models the service
  lists for it, with calls that cost nothing: Groq's and an OpenAI-compatible server's list of
  models, the models of each of a Deepgram key's projects (each speech voice under its model), and
  Gemini's list, which is the same for every key. The page shows the ones the gateway can use, and
  keeps them until the next test. **Choose models** sets a service's `stt_models` and
  `tts_models`; on **Routes**, **Add a service** adds a target to a step and the pencil changes
  one, with the models its key can use first. Health check warns (`model_not_offered`) about a
  route whose key's last test did not list its model. `POST /admin/api/config/changes` has
  `add_target`, `replace_target` and `service_models`.
- Voices and languages on the web page. **Routes** lists each voice alias with its voice on each
  service, says where a route has a service with no voice for one, and adds, renames, names and
  removes them; sets a speech route's default voice and language; and switches `[language]`
  `detect` and `enforce`. `[voices.display_names]` gives an alias a name for the page.
  `GET /admin/api/voices` reads them, and new changes of `POST /admin/api/config/changes` make
  them.
- Deepgram and Gemini on the web page: **Add a service** offers them and tests their keys with a
  call that costs nothing (Deepgram's list of projects, Gemini's list of models). **Speak** lists
  voice names first, then each service's voices with their languages, offers only the file types
  the chosen routes make, and says which language a text was spoken in. **Listen** asks a route
  that gives no timed segments, such as Gemini, for word timings instead, or for the text alone
  with a prompt. The admin API gives the speech `formats` of each route and model and whether it
  gives `segments`.
- Deepgram's answer 403, which it gives for a model the project has no access to and for one it
  does not have, is `invalid_request`, not `provider_auth`: a wrong model fails that request and the
  key stays in use for every other model. Seen in the live run of 2026-12-20.
- Deepgram and Gemini checked against the providers on 2026-12-20: their live tests passed with
  recording on (Deepgram 16, Gemini 13), and the test suite replays the recorded answers, in
  English, Hindi and Gujarati. What passed is `done` in `PROVIDERS.md`; Deepgram's speed and its
  four speech formats, and Gemini's bare language codes and inline audio, among them.
- Browser tests of Deepgram and Gemini against a fake service: a key test, speech and a
  transcription each. The `fake-addresses` feature, which only these tests build with, lets those
  two kinds take a `base_url`.
- A guide to the web page, `docs/dashboard.md`, with the pictures the visual tests take, an
  accessibility statement and a checklist for testing with screen readers.
- Release checks for the web page in CI: Lighthouse on every page, signed in, held to 95 in
  performance, accessibility and best practices and to the speed budgets; a licence check of every
  npm package the built page ships; and a browser test that opens every page in a test language and
  at 320 and 640 pixels wide. `localStorage["speakmux.language"] = "pseudo"` shows the test
  language.
- Access keys for apps, made on the web page's **Access keys**: one per app, shown once with Copy,
  kept by the store as a SHA-256 only, and turned off, renamed or deleted from the page. A key
  turned off is refused from the next request on. Activity names the app of each request and filters
  by it, Usage sums by app, and the export has an `app` column. The page can require a key from
  apps (`require_keys`). Home's **Connect an app** gives the address and an example in Python,
  JavaScript and curl.
- An admin password for the web page. On the first start `speakmux serve` prints a setup link,
  good once within an hour, to choose it; then the page asks for it. Sessions are an `HttpOnly`,
  `SameSite=Strict` cookie, ended after 12 hours idle or 7 days. Failed tries slow down by address.
  `speakmux admin reset-password` sets a new password and signs every browser out. The admin API
  answers only this computer unless `[admin] allow_remote = true`.
- The store, a SQLite file next to the configuration (`[store] path`), which keeps the password hash
  and the sessions. The crate `speakmux-store`.
- The admin API under `/admin/api`: session, setup, sign-in and sign-out, status, services, routes,
  health, and the problems of the configuration file as it is now on disk. It is described in
  OpenAPI, generated by `cargo xtask gen-api`, and the page's types are generated from it.
- Pages **Services**, **Routes** and **Health check**, and on **Home** the setup steps left and a
  note when something needs a look. Health check gives a plain fix for each problem of the file and
  says when a resting service is back.
- `display_name` on a provider entry and a chain, shown by the web page.
- The usage log, `[usage]`: a row in the store for each speech request and each of its attempts,
  with no text, audio, key or header, written in batches so that it never slows a request, and kept
  `retention_days` (90 by default). **Activity** lists the requests with who answered and what was
  tried, **Usage** sums them by service, model and day with a CSV export, **Home** shows today's
  numbers, and **Speak** and **Listen** show the estimated cost of each result.
- Changing settings from the web page, applied to the next request without a restart. **Services**
  adds a service in three steps, tests a key with a call that costs nothing (the list of models),
  adds keys and turns them off and on, renames and removes services. **Routes** moves steps and
  services up and down, turns retry, fallback and health on and off, and renames routes, with the
  changes waiting in a bar with Save and Discard. Every save can be undone, and **Health check**
  reloads a file changed by hand.
- The gateway changes `config.toml` in place and keeps its comments. A change is checked and built
  as `serve` does before anything is written, starts from the version the gateway runs so that a
  hand edit is never overwritten, and keeps the file before it in `backups` (the last 10). The
  health of targets that did not change carries over.
- `secret:NAME` keys, next to `env:NAME`: a key pasted on the page goes to `secrets.toml` next to
  the configuration, readable by its owner only; `serve` refuses to start while others may read it.
  The page shows a key's name, last four characters, when it was added and its last test, never
  the key.
- Estimated costs, from each model's price in its manifest. A price now names the page it was read
  from (`source`), and `check-manifests` refuses one without it. Groq's `cost_estimate` is `partial`.
- The web page, served by the gateway at its own address. **Home** shows whether the gateway runs
  and how to connect an app, **Speak** turns text into speech with a chosen route or service and
  voice, and **Listen** turns a recording, a file or a sample into text, with a check of its accuracy
  against the expected words. Each result shows which service answered, how long it took and what
  was tried before. Built with React 19, React Aria Components, TanStack Router and Query, Tailwind
  4 over the design tokens, and Lingui. `cargo xtask web` builds it; the feature `web-ui`, on by
  default, embeds it in the binary.
- Security headers on the page: a Content Security Policy with no inline script,
  `X-Content-Type-Options`, `Referrer-Policy`, `Permissions-Policy`, and the cross-origin opener and
  resource policies. Files are served Brotli compressed when the browser takes it, with an `ETag`,
  and hashed assets are cached for a year.
- Web tests: Playwright in Chromium, Firefox, WebKit and a phone against the real gateway and a fake
  provider, axe checks for WCAG 2.2 AA on every page and every Storybook story, screenshots in light
  and dark on three screen sizes, size budgets and a check for unused code. CI runs them all.
- The provider kind `deepgram`: Nova-3 for speech to text and Aura-2 for text to speech, with an
  adapter of its own. A clip is sent as the raw body, the key as `Authorization: Token`. Without a
  `language` Deepgram is asked to find it. A `prompt` is sent as key terms, which Deepgram bills as an
  add-on. The 90 voices of Aura-2 are fixed in code, each named without its model (`thalia-en` for
  `aura-2-thalia-en`) and with its language. Speech comes as WAV, PCM, MP3, Opus or FLAC, at a speed
  from 0.7 to 1.5. Its limit of 2,000 characters lets the gateway speak longer text in pieces.
  `mip_opt_out` is not sent yet. See `docs/providers/deepgram.md`.
- The provider kind `gemini`: Gemini's transcription model and its two speech models, through the
  Interactions endpoint, with the clip inline as base64 and `store` set to false. A `prompt` is sent
  as a custom vocabulary, and word timings are given; segments, alone or together with words, and a prompt
  together with word timings, are refused before a call. The 30 prebuilt voices are fixed in code. `instructions` are
  sent as the style of the speech. Speech comes as WAV or PCM, with no speed. See
  `docs/providers/gemini.md`.
- Both adapters are tested against answers written from the providers' documentation, and through
  the gateway end to end: chains that fall back from Groq to each of them, voice aliases and chains
  for a language, and that no key, provider message or provider address reaches an answer, a header
  or the log. Each has live tests and a scrubber for its recordings.
- `scripts/e2e/openai_sdk.py --provider deepgram|gemini`, with a configuration for each in
  `scripts/e2e/`, runs the OpenAI Python SDK through the gateway against Deepgram or Gemini. Its
  README gives the steps and the number of requests each run makes.
- The manifest's `auth` takes `token`, for `Authorization: Token <key>`.
- Decision record 0008: the Deepgram and Gemini adapters. It is accepted.
- Voice aliases, in `[voices]` and `[voices.aliases.<name>]`: one name with a voice for each provider
  entry or `provider/model`, and optionally for each language. An alias comes before a provider's own
  voice of the same name, so `alloy` can be one, and its name is never sent to a provider. A target
  the alias has no voice for is refused before a call. `GET /v1/audio/voices` lists the aliases of a
  chain in `aliases`.
- `default_voice` and `default_language` on a speech chain, and `languages` on a chain of either
  kind, which hands a language to another chain of the same kind. A speech request may leave out
  `voice` when its chain has a default one.
- The language of a request, in `[language]` and `[language.scripts]`: the `language` the client
  sends, else for speech the script of the text (Devanagari is Hindi and Gujarati script is Gujarati
  by default; Arabic, Bengali, Gurmukhi, Kannada, Malayalam, Odia, Tamil and Telugu can be named),
  else the chain's `default_language`. A target whose model lists its languages and not this one is
  refused with `unsupported_language` before a call. The answer names the language in
  `X-Speakmux-Language`, and the log line names it and the chain that ran when another chain than
  the one in the request ran it.
- `speakmux check-config` shows the aliases, the language settings and each chain's defaults and
  `languages`. It warns of a `default_voice` alias with no voice for a target of its chain, of a
  `default_voice` that names an alias while aliases are off, and of a chain or a `default_language`
  whose models list no fitting language. `speakmux serve` warns at start of a voice an alias names
  that its target's provider does not list.
- Decision record 0007: voices and languages. It is accepted, and states the rules as they are built.
- The gateway server, the crate `speakmux-server`, and the command `speakmux serve` that runs it. It
  answers `POST /v1/audio/transcriptions`, `POST /v1/audio/speech`, `GET /v1/models`,
  `GET /v1/models/{model}`, `GET /v1/audio/voices` and `GET /health` in the format of the OpenAI API
  where that has one. A request names a chain or a `provider/model`. See `docs/api.md`.
- Gateway keys, in `[server.auth]`, as references to environment variables. Every request but
  `GET /health` needs one. Authentication can be turned off only while the gateway listens on a
  loopback address.
- The settings of the server, in `[server]`: the address, the largest body, the speech format when a
  request names none, the deadline of a direct request, time limits for the headers, the body and
  stalled writes, the time requests get when the gateway stops, the most connections, and whether a
  provider's own error text is logged.
- `stt_models` and `tts_models` on a provider entry: the models a request may name directly on each
  side.
- Limits before a call. A request over a limit of a model's manifest (bytes, clip length, characters,
  formats), or with a voice the target does not list, is refused for that target without a call, and
  the chain moves on. The answer to a refused voice names the field `voice` and the endpoint that lists
  the voices.
- Long text in pieces. Text over a model's limit is split at sentence ends, spoken by one target piece
  by piece, and joined, for WAV and PCM. `[chunking]` has the switch and `max_pieces`.
- Error answers in the OpenAI shape with sixteen stable codes, one HTTP status for each, and fixed
  messages that hold nothing of a provider. A 429 or 503 has `Retry-After` when the end of a quota
  cooldown is known, and `provider_auth` has `X-Should-Retry: false`. Requests that make no call because
  only rejected keys are left get `provider_auth` too.
- A limit of 64 KiB on the headers of a request, held in memory before the key is checked.
- The response headers `X-Speakmux-Attempts`, `X-Speakmux-Provider`, `X-Speakmux-Model`,
  `X-Speakmux-Latency-Ms` and `X-Speakmux-Ignored`, which names `instructions` and `language` of a
  speech request when the provider's adapter did not use them.
- A log line for each request and each attempt, on standard error. The line of an attempt has the
  gateway's own reason when it refused to send the request.
- An end-to-end script with the OpenAI Python SDK, `scripts/e2e/`.
- Decision record 0006: the HTTP server and the public API. It is accepted, and states the rules as
  they are built.
- `docs/api.md`, and a quick start in `README.md`.
- The configuration file, read by `speakmux_core::config`: provider entries, chains of steps, and
  the routing sections `[retry]`, `[fallback]`, `[health]` and `[latency]`, each of which can be
  set for the whole gateway and overridden on one chain. An unknown key, a missing key, a value of
  the wrong type or out of range, and an entry written twice are errors with the file, the line
  and the column. A credential is written `env:NAME`; a configuration value never holds the
  secret, and an error does not repeat text that may be one. See `docs/configuration.md`.
- A provider registry in `speakmux-providers`, which builds the adapters a configuration asks
  for, one for each credential, and says which kinds of chain a provider kind serves. It knows
  the kinds `groq` and `openai_compatible`.
- Routing in `speakmux_core::routing`. Four parts, each with its own switch and tested alone: a
  retry policy with exponential backoff, a fallback rule with a switch for each group of errors,
  a health tracker with cooldowns, and a selector with the strategies `ordered`, `round_robin`
  and `latency`. A chain engine composes them and enforces the deadline of each step and of the
  chain. A request that a provider calls invalid stops the chain, except with status 404: that
  says one target does not know its model or its path, so the chain moves on to the next target.
  See `docs/routing.md`.
- `speakmux check-config`, which checks a configuration file and prints the provider entries,
  the chains and the value of every routing switch for every chain, with a mark that says where
  each value comes from. It checks provider kinds and base URLs against the registry, says
  whether each environment variable is set, and resolves and prints no secret. It warns of a chain
  that names a model the provider's manifest does not list.
- `ProviderError::is_providers_fault`, which says whether a failure shows the provider itself to
  be slow, unreachable or broken.
- The error code `chain_kind_mismatch`, for a request sent to a chain of the other kind.
- Decision record 0005: retries, fallback, selection and health. It is accepted, and states the
  rules as they are built.
- The guides `docs/configuration.md` and `docs/routing.md`.
- The provider interface in `speakmux-core`: speech-to-text and text-to-speech request and
  response types, the `SttProvider` and `TtsProvider` traits, and `ProviderError`, whose kinds
  map to the gateway's error codes. A credential is held as a secret and is left out of debug
  output.
- `http_client` and `http_client_from` in `speakmux-core`, which build the HTTP client a provider
  uses.
- A conformance kit in `speakmux-core`, behind the `testkit` feature: recordings of provider
  answers, a server that replays them, a capture server that a live test uses to record an
  answer, one check for each capability that has one, and the `provider_conformance!` macro, which
  generates the tests `cap_<section>_<key>` and `unsupported_<section>_<key>`.
- The `openai_compatible` adapter for servers that use the OpenAI audio format. A vendor built on
  it states the voices of each of its models, the capabilities it does not support and its PCM
  sample rate; a request for something it does not support is refused before it is sent. For a
  vendor without a speaking speed, a speed of exactly 1.0 is not refused: the request is sent
  without the `speed` field. The voice list is the list of the model asked about, and is empty
  for a model without one.
- The Groq provider. Speech to text (plain transcription, language hint, prompt, segment timings
  and word timings) and error mapping are `done`: they pass against recorded answers, passed live
  on 2026-12-11 and passed end to end through the gateway on 2026-12-15. Quota detection
  is `partial`; its recording is built from Groq's documented answer, because the live tests
  do not provoke a rate limit.
- Groq text to speech. Synthesis, WAV output and the voice list are `done`: they passed end to end
  through the gateway on 2026-12-15, on both Orpheus models. Synthesis also passes against a
  recorded answer and passed live on 2026-12-11 on both models. WAV output passes against a recorded
  answer and passed live on the English model only. Both recorded answers are from the English
  model. The voice list has no recorded answer: each model has its own list, fixed in code from
  Groq's documentation. The live tests synthesize with the voices `troy` and `autumn` on the English
  model and `abdullah` on the Arabic model, and Groq rejected an Arabic voice for the English model;
  no test synthesizes with the other nine voices. MP3, Opus and PCM output are `unsupported`: Groq
  rejected them, and the provider refuses any format but WAV before a request is sent. A speaking
  speed is `unsupported` as well, though Groq did not reject it: on 2026-12-11 Groq accepted a speed
  of 1.25 and of 2.0 on the English model, and the speech took as long as without one. The provider
  refuses a speed other than 1.0 with `unsupported_capability` before a request is sent; a speed of
  1.0 is sent without the `speed` field. Splitting long text is built in the gateway and stays
  `planned` for Groq, because it has no conformance test. A new Groq account must accept the terms
  of the speech models in Groq's console first.
- Live tests for Groq. They are ignored by default, read the key from `GROQ_API_KEY`, and save
  recordings only when `SPEAKMUX_RECORD` is `1`. The request id in an answer is replaced with
  zeros before it is saved, and an answer that cannot be cleaned with certainty is not saved. A
  speech answer is saved as it is; of a WAV file, every chunk but the format and the samples is
  searched for an id first. A WAV file whose format chunk is longer than 40 bytes, or whose
  samples are said to be longer than the file, is not saved; a sample length of `0xFFFFFFFF`,
  which Groq writes for "not known", is accepted.
- Test audio in `testdata/audio/`: ten short clips in English, Hindi and Gujarati, recorded by the
  maintainer and released under Apache-2.0.
- Documentation pages for providers in `docs/providers/`.
- Decision record 0004: one folder for each vendor, capability status for each model, and
  evidence from the compiled test list.
- A manifest may give a reason for a side the provider does not offer (`unsupported_reason`), a
  model may lower a capability for itself, and a model has its own `live_verified` date.
  `PROVIDERS.md` lists the models and marks one without a date as untested.
- Cargo workspace with the `speakmux-core`, `speakmux-providers`, `speakmux` and `xtask` crates,
  and a workspace lint policy: no `unwrap`, `expect`, `panic!`, `todo!()`, `unimplemented!()`,
  `unreachable!()` or `dbg!` outside tests, and a doc comment on every public item.
- Provider manifest types, a parser and validation rules in `speakmux-core`.
- Each `stt` or `tts` section in a manifest needs at least one model of that kind
  (`SectionWithoutModel`), so a provider with no models is never listed as Paid.
- Validation rules for manifest values: a price amount is finite and not negative
  (`InvalidPrice`), `name` is not blank (`EmptyName`), `homepage`, `docs` and `terms` start with
  `http://` or `https://` (`InvalidUrl`), `tracking_issue` is not 0 (`InvalidTrackingIssue`), and a
  model limit is not 0 (`InvalidLimit`).
- `cargo xtask check-manifests`, which checks every provider manifest and its tests.
- `cargo xtask gen-providers`, which generates `PROVIDERS.md` from the manifests, and
  `cargo xtask gen-providers --check`, which fails when `PROVIDERS.md` is out of date.
- A `--repo-root <path>` option for every `cargo xtask` command, to run it on another checkout.
- A provider manifest template and the add-a-provider guide. The guide covers the manifest, the
  code, live tests, recordings, the `provider_conformance!` macro and the documentation page.
- A React and TypeScript skeleton in `web/` with lint, format check, type check and tests.
- Contributor documents: `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, issue forms, a
  pull request template and decision records in `docs/adr/`.
- Continuous integration on GitHub Actions: formatting, lints, tests, documentation, provider
  manifests, licences, the minimum supported Rust version, builds on five platforms and the web
  checks, on every pull request and once a week on `main`. Dependabot proposes weekly updates for
  Cargo, npm and the workflows, grouping minor and patch updates.

### Changed

- The sidebar of the web page shows no scrollbar, and on a desktop it collapses to its icons with
  the button beside the name; the choice is kept in the browser and set before the page draws.
  The theme button is at the top right of every page, in place of the switch in the sidebar.
- The sample clips of Listen are about a third smaller: the silence at their ends is cut.
- The wide tables of Usage scroll inside an area that the keyboard can reach.
- With authentication on, a file that lists no gateway key is served: apps then need an access key
  made on the web page. `check-config` notes it instead of refusing the file. A program that builds
  the gateway without a store still refuses it.
- The web page's Speak and Listen call `/admin/api/playground` as the signed-in admin. The page no
  longer asks for a gateway key.
- While authentication is off, the gateway answers only requests addressed to this computer's own
  names (`localhost` and loopback addresses) and refuses requests a browser marks as cross-site,
  with `403 forbidden_host`. A web page elsewhere could otherwise reach it through the browser.
- `SttDetail` has a fourth value, `WordsAndSegments`, for a transcription that asks for word and
  segment timings together; `Words` now means words alone. An adapter that gives no segments can
  refuse the pair instead of answering it without segments.
- A speech request whose language is known is refused by a model that lists its languages and not
  this one, with `unsupported_language`. Before, Hindi text sent to Groq's English model came back as
  audio that did not speak it, with status 200. `enforce = false` in `[language]` turns the check off.
- The language of a text to speak is found from its script by default. `detect = false` in
  `[language]` turns it off.
- `X-Speakmux-Ignored` names `language` only when the client sent it, not when it was found or came
  from the chain.
- Running `speakmux` without a command prints the help and exits with code 2. It used to print
  nothing and exit with 0.
- `cargo xtask check-manifests` takes its evidence from the list of tests compiled into
  `speakmux-providers`, not from a search of the source text. A manifest must have both `[stt]`
  and `[tts]`, each filled in or carrying a reason.
- The licence check covers the six intended release platforms: Linux, macOS and Windows, each on
  x86_64 and arm64.
- A provider id is a snake_case Rust identifier: a lowercase ASCII letter, then lowercase ASCII
  letters, digits and `_`. A `-` is no longer allowed, because each provider folder is also a Rust
  module. The generic adapter's id is `openai_compatible`.

### Fixed

- Home on the web page no longer jumps while it loads: what stands below the title is drawn once, when
  the first answers of the gateway are in.
- On Windows a gateway could fail to start, or a change of its settings to be saved, when another program
  such as `speakmux status` read the file at that moment. It is written again for up to two seconds.
- A provider's answer that redirects to another host is no longer followed. The HTTP library would have
  sent the headers that carry a Gemini or Gnani key along.
- **Stop recording** on Listen did nothing when clicked or tapped: the ring that pulses around it
  was drawn over the button and took the press. Only the keyboard could stop a recording.
- The JSON body of a speech request is read without making a tree of values of it. A body made of
  long lists of small objects or of numbers took 39 to 87 times its size in memory; it now takes
  at most about 6 times, which is also the most measured for any other shape, such as one long text
  or a long member name with escapes (5 MiB bodies, in one piece and in pieces). A request that
  was accepted is read as before and gives the same answer, and a wrong field gets the same
  error. The one difference is in what is skipped: a member the gateway does not read, or a part
  of a wrong field, is now checked for its JSON structure alone, so nesting past 128 levels, an
  invalid escape such as a lone surrogate, or a number out of range inside it no longer makes the
  body invalid.

### Security

- The limit on failed sign-ins and setup codes also holds for tries sent at the same time. A sign-in
  now counts before its password is checked, and a right password takes the count back; before, tries
  that arrived together were all checked. At most two passwords are hashed at a time and at most 16
  requests wait for that or run, so sign-ins can no longer make the gateway's memory grow without
  bound.
- With `[admin] allow_remote = false`, the default, the admin API no longer answers requests that a
  reverse proxy on the same computer passes on. It refuses, with 403 `admin_not_local`, a request with
  a forwarding header such as `X-Forwarded-For`, and one whose `Host` or `Origin` does not name this
  computer. Open the page as `localhost` or `127.0.0.1`. If you run a proxy in front of the gateway,
  check that it does not forward `/admin/api`: a proxy that rewrites `Host` and adds no forwarding
  header cannot be told from a local program. `docs/configuration.md` has an example for nginx.

### Planned

- A sponsor button (`.github/FUNDING.yml`), once the maintainer's sponsorship accounts exist.
- Moving to TypeScript 7, once typescript-eslint supports it.

[Unreleased]: https://github.com/parekh-akhil/speakmux/commits/main
