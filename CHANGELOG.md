# Changelog

All notable changes to this project are recorded in this file.

The format is based on [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and this
project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html). While the first number is 0, a
new second number may change settings or the API, and this file says how.

## [Unreleased]

### Added

- **Parakeet v3 by NVIDIA** for speech on this computer: `speakmux model get parakeet-v3`, a download of 488 MB. It is
  quick and writes 25 languages of Europe with punctuation, but no Hindi or Gujarati.
- **Paradee 8M v1.3 by Sahil Mahendrakar** for speech on this computer: `speakmux model get paradee-1.3`, a download
  of only 11 MB. It speaks English, Hindi, French and Spanish in eight voices, several times faster than
  Supertonic. The dictionaries of English it needs make the program about 24 MB larger.
- **Voice agents.** An `[agents.<name>]` in the settings file joins a route that listens, a language model you choose and a
  route that speaks. Talk with it on the new page **Talk**, or from an app at `/v1/realtime?model=<name>`, with the
  messages of OpenAI's Realtime API. You can speak over it. It is not tried with a real language model yet.
- **Monitoring**, off until you turn it on with `speakmux metrics on`, on Health check or in `[metrics]`: requests,
  errors, delays and estimated cost for your own tool. Prometheus reads them at `/metrics`, and the gateway can send
  them to an OpenTelemetry collector. `docs/monitoring.md` comes with a Grafana dashboard and alerts.
- **Usage counts for the project**, off unless you turn them on. `speakmux telemetry show` prints everything a weekly
  report would say, and `docs/telemetry.md` explains each field. This version has no address to send to, so it
  sends nothing and does not ask.
- **Sarvam**, with your own key: speech to text with Saaras in 23 Indian languages, and speech with Bulbul in eleven,
  streamed too. It is built from Sarvam's documentation and has not been tried with Sarvam itself yet.
- **Cloned voices.** Record someone who agreed to it for 5 to 30 seconds, and speak in their voice: on the new page
  Cloned voices, with `speakmux voice clone`, and in any app by the name you give the voice. Gnani makes the voices
  with its model `vachana-vc-v1`. The recording is not kept, and a voice can be deleted. It was tested with
  answers written from Gnani's documentation, not yet with Gnani itself.
- `speakmux.db` gets tables for the usage counts and the cloned voices at the first start, after which an older version refuses the file.

### Fixed

- **`speakmux autostart off` deletes the systemd service file** that `start` wrote on Linux, unless the gateway runs.
  Nothing deleted it before. To remove speakmux, run `speakmux stop` first and then `speakmux autostart off`.
- `check-config` prints the fields of `[billing.openai]`, which it left out.
- **The Windows install script** no longer ends with an error when a virus scanner still reads the new program. The
  program was installed, but the script did not get to your Path or say how to go on.

## [0.1.0] - 2026-12-30

The first release: a self-hosted gateway that puts speech-to-text and text-to-speech providers, and models on
your own computer, behind one API in the format of OpenAI's.

### Added

- **One API.** `POST /v1/audio/transcriptions`, `POST /v1/audio/speech`, `GET /v1/models` and
  `GET /v1/audio/voices`, which OpenAI's SDKs use after a change of the base URL and the key. Speech can be
  streamed while it is made. `GET /v1/realtime` transcribes live, over a WebSocket.
- **Providers in the cloud**, with your own keys: Deepgram, Gemini, Gnani and Groq for both directions, OpenAI
  for speech to text, and any server that speaks OpenAI's audio format. `PROVIDERS.md` says what each can do
  and what has been checked with the provider itself.
- **Speech on this computer**, with no key and no network: Whisper and Omnilingual write down what is said, in
  about 100 and more than 1,600 languages by their makers' account, and Supertonic speaks 31. A model is
  downloaded only when you ask for it and agree to its licence. The `lite` builds leave this out.
- **Routes.** A name your app uses as its model, with providers in the order you choose: when one fails, is out of
  quota or does not know the language, the next one answers. Retries, deadlines, round-robin and
  lowest-latency order, several keys for one provider, and a rest for a key or a provider that keeps failing.
- **Voices and languages.** One voice name for whatever provider answers, a route for each language, and the
  language of a text found from the letters it is written in, for 22 scripts from Amharic to Thai.
- **A web page**, built into the program: try speech in both directions and compare up to three services side by
  side, add providers and keys, change routes without a restart and undo it, make a key for each app, and see
  every request and what it cost. It works by keyboard, on a phone, in light and dark, and is
  built for screen readers.
- **Commands.** `speakmux setup` leads from nothing to a running gateway. Others start it in the background and
  at sign-in, add providers and keys, download models, speak a text or write down a recording, and show use and
  cost.
- **Costs.** An estimate for each request from the provider's published price or one of your own, and beside it
  what Deepgram billed for the request and OpenAI for the day.
- **Proxies.** HTTP, HTTPS and SOCKS5 proxies for all providers, one provider or one key. Pass-through of a
  provider's own API with a key of the gateway, which is off until you turn it on.
- **A skill for AI agents**, in `skills/speakmux`: with it an agent installs speakmux, speaks, transcribes and connects
  an app, and asks you first. `docs/agents.md` has the prompt to give it.
- **Downloads** for Linux and macOS on x86-64 and ARM64 and for Windows on x86-64, with checksums and one line that
  installs them, and a Docker image.

### Known limits

`KNOWN_ISSUES.md` lists what does not work yet and why. A gateway that other computers reach needs a proxy with
HTTPS in front of it: see "Before you expose the gateway to a network" in `docs/configuration.md`.

[Unreleased]: https://github.com/parekh-akhil/speakmux/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/parekh-akhil/speakmux/releases/tag/v0.1.0
