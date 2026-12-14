# speakmux

[![CI](https://github.com/parekh-akhil/speakmux/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/parekh-akhil/speakmux/actions/workflows/ci.yml?query=branch%3Amain)

**Every speech engine, one API.**

speakmux is a self-hosted, open-source AI gateway for voice AI: it puts many speech-to-text and
text-to-speech providers, cloud and local, behind one OpenAI-compatible API. Switch provider by
changing configuration, not code.

> **Status: early development.** There is no usable release yet, and the gateway cannot be run.
> This repository is public from the first commit so the design and the work can be followed and
> discussed in the open.

## Status

What is built:

- The provider manifest format, and a checker that compares each manifest with the provider's
  compiled tests. [PROVIDERS.md](PROVIDERS.md) is generated from the manifests.
- The provider interface: the speech-to-text and text-to-speech request and response types, the
  provider traits and one error type.
- A conformance kit that replays recorded provider answers, so provider tests need no key.
- An adapter for servers that use the OpenAI audio format.
- One provider, [Groq](docs/providers/groq.md). Its speech to text and its text to speech were
  checked against recorded and live answers on 2026-12-11. The best status of a speech capability
  is `partial`, because the end-to-end run through the gateway cannot be made yet.
- The configuration file: provider entries with one or more keys, chains of steps, and a switch
  for every routing behaviour. A key is a reference to an environment variable and is never
  written in the file. `speakmux check-config` checks a file and prints what it will do. See
  [docs/configuration.md](docs/configuration.md).
- The chain engine: retries with backoff, fallback to the next target, round-robin and latency
  selection among keys and providers, and cooldowns for a key that is rejected or out of quota
  and for a target that keeps failing. See [docs/routing.md](docs/routing.md). It is tested with
  recorded provider answers; with no server, nothing else reaches it yet.

What is not built yet:

- The gateway server and its public API. The `speakmux` binary has one command, `check-config`.
  It cannot serve a request.
- Limits on input, and splitting long text.
- Chains for one language, and a provider without a key.
- The dashboard. `web/` holds only the toolchain and a minimal shell.
- Every other provider, and the local engines.

What is not verified:

- Text longer than Groq's documented limit of 200 characters for one speech request. speakmux
  does not split text yet.
- The routing defaults (waits, cooldowns, the weight of the latency average). They are starting
  values and are not tuned against real traffic.

Groq returns speech as WAV only, and speakmux refuses a request for another format. Groq accepted
a speaking speed and ignored it when this was checked on 2026-12-11, so speakmux refuses a speed
other than 1.0 for Groq. A new Groq account must accept the terms of the speech models in Groq's
console before text to speech works.

The sections below describe the plan for v1, not what works today.

## What it will do (v1)

- **One API for speech-to-text (STT/ASR) and text-to-speech (TTS).** `POST /v1/audio/transcriptions`
  and `POST /v1/audio/speech` in the OpenAI wire format, so existing OpenAI SDKs work by changing
  the base URL.
- **Many providers behind it.** Deepgram, Gemini, Groq, OpenAI, Cloudflare Workers AI, AssemblyAI,
  ElevenLabs, Soniox, MiniMax, xAI, and Indian-language providers (Gnani, Sarvam, YourVoic), plus
  any OpenAI-compatible server.
- **Local engines built in.** Offline Whisper speech-to-text and local text-to-speech, with no
  account needed.
- **Fallback chains.** Ordered providers with deadlines, selectable per language (including Hindi
  and Gujarati).
- **A comparison playground.** Speak once or type once, and compare providers side by side on
  latency, cost and accuracy.
- **Proxies.** Outbound proxies for provider calls, and pass-through of provider-native APIs.
- **Bring your own keys.** speakmux never shares or resells provider access.
- **One small binary.** Rust core with the React dashboard embedded.

Streaming, WebSocket and realtime voice are planned after v1.

## Project documents

- [PROVIDERS.md](PROVIDERS.md): the status of every provider, generated from the provider manifests.
- [CONTRIBUTING.md](CONTRIBUTING.md): how to set up, what to check, and how to send a change.
- [docs/design.md](docs/design.md): the v1 design.
- [docs/configuration.md](docs/configuration.md): every section and field of `config.toml`, and
  how to check a file.
- [docs/routing.md](docs/routing.md): what happens to a request in a chain, with examples.
- [docs/contributing/add-a-provider.md](docs/contributing/add-a-provider.md): how to add a provider.
- [docs/providers/](docs/providers/): one page for each provider.
- [docs/adr/README.md](docs/adr/README.md): the decision records.
- [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md): how we expect people to treat each other.
- [SECURITY.md](SECURITY.md): how to report a security problem.

## Contributing

Ideas and provider requests are welcome in issues. To change the code or the documents, read
[CONTRIBUTING.md](CONTRIBUTING.md) first.

## License

Apache-2.0. See [LICENSE](LICENSE).
