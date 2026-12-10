# speakmux

[![CI](https://github.com/parekh-akhil/speakmux/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/parekh-akhil/speakmux/actions/workflows/ci.yml?query=branch%3Amain)

**Every speech engine, one API.**

speakmux is a self-hosted, open-source AI gateway for voice AI: it puts many speech-to-text and
text-to-speech providers, cloud and local, behind one OpenAI-compatible API. Switch provider by
changing configuration, not code.

> **Status: design stage.** There is no usable release yet. This repository is public from the
> first commit so the design and the work can be followed and discussed in the open.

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
- [docs/contributing/add-a-provider.md](docs/contributing/add-a-provider.md): how to add a provider.
- [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md): how we expect people to treat each other.
- [SECURITY.md](SECURITY.md): how to report a security problem.

## Contributing

Ideas and provider requests are welcome in issues. To change the code or the documents, read
[CONTRIBUTING.md](CONTRIBUTING.md) first.

## License

Apache-2.0. See [LICENSE](LICENSE).
