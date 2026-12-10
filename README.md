# speakmux

**Every speech engine, one API.**

speakmux is a self-hosted, open-source gateway that puts many speech-to-text and text-to-speech
providers, cloud and local, behind one OpenAI-compatible API. Switch provider by changing
configuration, not code.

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

## Contributing

Contribution guidelines, the provider status table and the "add a provider" guide arrive with the
first milestone. Until then, ideas and provider requests are welcome in issues.

## License

Apache-2.0. See [LICENSE](LICENSE).
