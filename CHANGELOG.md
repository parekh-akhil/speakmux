# Changelog

All notable changes to this project are recorded in this file.

The format is based on [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and this
project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

There is no release yet. The gateway runs from source and has three providers: Groq, Deepgram and
Gemini. Only Groq has been checked against the provider itself; every capability of Deepgram and
Gemini is `planned` until their live run. The web page has Speak and Listen; the dashboard is not
built.

### Added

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
  or the log. Their live tests and recording scrubbers are written and have not run yet.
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

- The JSON body of a speech request is read without making a tree of values of it. A body made of
  long lists of small objects or of numbers took 39 to 87 times its size in memory; it now takes
  at most about 6 times, which is also the most measured for any other shape, such as one long text
  or a long member name with escapes (5 MiB bodies, in one piece and in pieces). A request that
  was accepted is read as before and gives the same answer, and a wrong field gets the same
  error. The one difference is in what is skipped: a member the gateway does not read, or a part
  of a wrong field, is now checked for its JSON structure alone, so nesting past 128 levels, an
  invalid escape such as a lone surrogate, or a number out of range inside it no longer makes the
  body invalid.

### Planned

- A sponsor button (`.github/FUNDING.yml`), once the maintainer's sponsorship accounts exist.
- Moving to TypeScript 7, once typescript-eslint supports it.

[Unreleased]: https://github.com/parekh-akhil/speakmux/commits/main
