# Decision records

A decision record, also called an ADR (architecture decision record), is a short
page that explains one choice the project made: what the situation was, what was
decided, and what follows from it. The code shows what we built. A record shows
why, so a new contributor does not have to guess or reopen the same question.

## When to add one

Add a record when a choice:

- is hard or costly to reverse, such as a language, a storage format or a public
  interface;
- affects how contributors work, such as how provider status is tracked;
- rules something out on purpose, so people stop proposing it.

Do not add a record for a routine change that the code and the pull request
already explain.

## How to add one

1. Copy the newest record and give it the next number and a short name, for
   example `0004-short-name.md`.
2. Fill in the four sections below. Keep each one short.
3. Add it to the list on this page in the same pull request.

A record is not rewritten when the project changes its mind. Add a new record
that replaces it, set the old one's status to `Superseded by 000N`, and link
the two.

## Sections

- **Status:** `Proposed`, `Accepted` or `Superseded by` another record.
- **Context:** the situation and the options that were considered.
- **Decision:** what was chosen.
- **Consequences:** what becomes easier, what becomes harder, and what we accept.

## Records

| Record | Decision |
| --- | --- |
| [0001](0001-rust-core-react-ui.md) | Write the core in Rust and the dashboard in React |
| [0002](0002-provider-manifests.md) | Track each provider's status in a manifest checked by CI |
| [0003](0003-bring-your-own-key.md) | Bring your own key: no hosted service that shares provider keys |
| [0004](0004-provider-layout-and-capability-evidence.md) | One folder per vendor, per-model status, and evidence from the compiled test list |
| [0005](0005-routing-retries-and-health.md) | Retries with backoff, fallback rules, round-robin and latency selection, and health cooldowns |
| [0006](0006-http-server-and-public-api.md) | The HTTP server and public API: gateway keys, error answers, limits and splitting text |
| [0007](0007-voices-and-languages.md) | Voice aliases, a default voice, language detection and checks, and a chain for each language |
| [0008](0008-deepgram-and-gemini.md) | The Deepgram and Gemini adapters: wire forms, models, voices, prompts as terms, and what a live run sends |
| [0009](0009-web-app-and-admin-api.md) | The web app and admin API: playground first, styling, components, sign-in, storage, secrets and changes without a restart |
| [0010](0010-gnani-and-prices.md) | The Gnani adapter, and prices in tokens, rupees, with minimums, add-ons and set days |
| [0011](0011-billed-costs-and-prices.md) | What providers billed, read with the key that made each call, and prices of the owner's own |
| [0012](0012-openai-daily-costs.md) | What OpenAI billed, read by day with an admin key and shown beside the day's estimates |
| [0013](0013-streamed-speech.md) | Speech sent on while it is made: the first sound commits, OpenAI's `stream_format`, and what a break looks like |
| [0014](0014-live-transcription.md) | Live transcription over a WebSocket in the format of OpenAI's Realtime API: the open session commits, and an event of our own for words that may change |
| [0015](0015-commands-and-the-running-gateway.md) | The commands and the running gateway: one settings file, a lock, a key for each run, and one way to stop |
| [0016](0016-local-engines.md) | Speech models on this computer: the library, its checksum, which models, and a process of their own |
| [0017](0017-proxies-and-pass-through.md) | Outbound proxies by name for the gateway, a provider or a key, and pass-through of a provider's own API, off until turned on |
| [0018](0018-monitoring.md) | Numbers for the owner's own monitoring: what is counted, who may read them, and Prometheus and OpenTelemetry without new packages |
| [0019](0019-usage-counts.md) | Usage counts for the project: off until a yes, no number that stays, and made from the usage log |
| [0020](0020-cloned-voices.md) | Voices made from a recording: Gnani first, a name in every request, the speaker's yes, and no recording kept |
| [0021](0021-voice-agents.md) | Voice agents: a route that listens, a language model of the owner's choice and a route that speaks, with the messages of OpenAI's Realtime API |
