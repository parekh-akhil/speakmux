# speakmux

[![CI](https://github.com/parekh-akhil/speakmux/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/parekh-akhil/speakmux/actions/workflows/ci.yml?query=branch%3Amain)

**Every speech engine, one API.**

speakmux is a self-hosted, open-source AI gateway for voice AI: it puts many speech-to-text and
text-to-speech providers, cloud and local, behind one OpenAI-compatible API. Switch provider by
changing configuration, not code.

<p align="center">
  <img src=".github/demo.gif" width="800" alt="Demo of the Listen page with test providers: a sample clip is picked, the first provider is out of quota, the second one answers, and the text appears">
</p>

> **Status: early development.** The gateway runs from source and routes requests to
> [Groq](docs/providers/groq.md), [Deepgram](docs/providers/deepgram.md),
> [Gemini](docs/providers/gemini.md), [Gnani](docs/providers/gnani.md) and
> [OpenAI](docs/providers/openai.md). Groq, Deepgram, Gemini and Gnani have passed live tests
> against the provider itself; Gnani's recordings and its run through the gateway are still to
> come. OpenAI passed its live tests on 2026-12-24.
> There is no release yet, and the configuration and the API may
> still change. This repository is public from the first commit so the design and the work can be
> followed and discussed in the open.

## Quick start

You need [Rust](https://rustup.rs) and a [Groq API key](https://console.groq.com/keys). For speech,
[accept the terms](docs/providers/groq.md#accept-the-model-terms-first) of the Orpheus model in
Groq's console first. The commands are for a POSIX shell, such as `bash`, which comes with Git for
Windows too.

1. Get the source:

   ```sh
   git clone https://github.com/parekh-akhil/speakmux.git
   cd speakmux
   ```

2. Save this as `config.toml` in that folder. It holds no key, only the names of two environment
   variables:

   ```toml
   [server.auth]
   keys = ["env:SPEAKMUX_GATEWAY_KEY"]

   [providers.groq]
   credentials = ["env:GROQ_API_KEY"]
   ```

3. Set the two variables. The first is a key you make up: clients send it to the gateway. The second
   is your Groq key.

   ```sh
   export SPEAKMUX_GATEWAY_KEY="a-long-random-text"
   export GROQ_API_KEY="your-groq-key"
   ```

4. Check the file, then start the gateway:

   ```sh
   cargo run -p speakmux -- check-config --config config.toml
   cargo run -p speakmux -- serve --config config.toml
   ```

   The gateway logs `speakmux is listening` with its address. It listens on `127.0.0.1:8080`, which
   only your own machine can reach. If another program uses port 8080, the gateway says that it could
   not listen and stops. Then add this table to `config.toml`, with a free port, and use that port
   in the next step:

   ```text
   [server]
   listen = "127.0.0.1:8090"
   ```

5. In a second terminal, in the same folder and with `SPEAKMUX_GATEWAY_KEY` set to the same value,
   turn a clip into text:

   ```sh
   curl http://127.0.0.1:8080/v1/audio/transcriptions \
     -H "Authorization: Bearer $SPEAKMUX_GATEWAY_KEY" \
     -F file=@testdata/audio/en-weather.wav \
     -F model=groq/whisper-large-v3-turbo
   ```

   and text into speech, saved as `speech.wav`:

   ```sh
   curl http://127.0.0.1:8080/v1/audio/speech \
     -H "Authorization: Bearer $SPEAKMUX_GATEWAY_KEY" \
     -H "Content-Type: application/json" \
     -d '{"model": "groq/canopylabs/orpheus-v1-english", "voice": "troy", "input": "This is a test."}' \
     --fail-with-body -o speech.wav
   ```

   If `curl` ends with an error, `speech.wav` holds the error as text, not audio.

To try it in a browser instead, build the web page into the gateway once. This needs
[Node.js](https://nodejs.org) 22 or newer:

```sh
cargo xtask web
cargo run -p speakmux -- serve --config config.toml
```

The first time, `serve` prints a setup link. Open it on the same computer and choose an admin
password; after that the page asks for that password. Then use **Speak** and **Listen**, add and
change services, keys and routes on **Services** and **Routes**, and see anything wrong with the
settings file on **Health check**. A change is saved to `config.toml` with its comments, used by the
next request, and can be undone. Forgot the password? `speakmux admin reset-password --config config.toml` sets a new one.
[docs/dashboard.md](docs/dashboard.md) shows every page and what it does.

Stop the gateway with Ctrl+C. From another terminal, `speakmux status`, `speakmux stop` and `speakmux web`
check it, stop it and open its page. Keep `config.toml` in `.speakmux` in your home folder and no command
needs `--config`: see [docs/commands.md](docs/commands.md).

An OpenAI SDK works too, with the base URL `http://127.0.0.1:8080/v1`
and the gateway key: [docs/api.md](docs/api.md) has the examples and every endpoint.

To try another model or provider when one fails, name the targets in a chain. A request then uses the
name of the chain, here `default-stt`, as its model:

```toml
[server.auth]
keys = ["env:SPEAKMUX_GATEWAY_KEY"]

[providers.groq]
credentials = ["env:GROQ_API_KEY"]

[chains.default-stt]
kind = "stt"
deadline_ms = 30000

[[chains.default-stt.steps]]
targets = ["groq/whisper-large-v3-turbo", "groq/whisper-large-v3"]
```

Read [before you expose the gateway to a
network](docs/configuration.md#before-you-expose-the-gateway-to-a-network) before you let other
machines reach it.

## Status

What works today:

- **The gateway**, `speakmux serve`: speech to text, text to speech, the lists of models and voices,
  and a health check, in the format of the OpenAI API. Every request but the health check needs a
  gateway key, unless you turn that off for a gateway that only its own machine can reach. See
  [docs/api.md](docs/api.md).
- **Chains**: retries with backoff, fallback to the next target, round-robin and latency selection
  among keys and providers, and cooldowns for a key that is rejected or out of quota and for a target
  that keeps failing. Each has its own switch. See [docs/routing.md](docs/routing.md).
- **Limits and long text**: a request over a model's limit is refused before it is sent, and text
  longer than a model accepts is spoken in pieces and joined, for WAV and PCM.
- **Voices and languages**: voice aliases, one name with a voice for each provider and model, so a
  client names one voice whatever answers; a default voice for a chain; the language of a text to
  speak found from its script (Hindi and Gujarati by default, eight more scripts to choose from); a
  model refused for a language it does not list; and a chain that hands a language to another chain.
  See [docs/configuration.md](docs/configuration.md#voices-and-languages).
- **Five providers**, each called live with a real key:
  - **[Groq](docs/providers/groq.md)**: transcription, language hint, prompt, segment and word
    timings, speech, voices and WAV output. Each passed against Groq itself through the gateway on
    2026-12-15, called with the OpenAI Python SDK.
  - **[Deepgram](docs/providers/deepgram.md)** (Nova-3 and Aura-2) and
    **[Gemini](docs/providers/gemini.md)** (its transcription and speech models), each with an
    adapter of its own. Both passed their live tests and a run through the gateway on 2026-12-20, and
    the test suite replays the answers recorded in the live tests.
  - **[Gnani](docs/providers/gnani.md)**: Prisma for transcription and Timbre for speech, in ten
    Indian languages, priced in rupees. Its 15 live tests passed on 2026-12-21. Their recordings are
    not in the repository yet and no run through the gateway is recorded, so the capabilities it
    serves are still `planned`, and the test suite uses answers written from Gnani's documentation.
  - **[OpenAI](docs/providers/openai.md)**: `gpt-transcribe` for transcription, through the
    OpenAI-compatible adapter. Speech is not offered: OpenAI shuts its speech endpoint down on
    2027-01-06. It is tested against answers written from OpenAI's API reference, and through the
    gateway with a fallback from Groq. It passed its live tests on 2026-12-24, and the test suite
    replays the answers recorded then.

  [scripts/e2e](scripts/e2e/README.md) has the scripts for a run through the gateway. Groq, Deepgram
  and Gemini have passed theirs; Gnani's is still to be made or recorded.
- **An adapter for servers that use the OpenAI audio format**,
  [`openai_compatible`](docs/providers/openai_compatible.md). No self-hosted server has been tested
  with it yet.
- **A web page to try and check it**, served by the gateway at its own address behind an admin
  password: **Speak** turns text into speech and **Listen** turns a recording, a file or your
  microphone into text, each showing which service answered and what was tried first. **Activity**
  and **Usage** show each request, what each service may have cost and what Deepgram billed. **Services** and **Routes**
  add services and keys, test a key for free and reorder routes without a restart, with Undo,
  **Access keys** gives each app a key of its own that can be turned off, and **Health check** says what is wrong with the settings file in plain words and which services rest
  after failing. It works by keyboard and screen reader, in light and
  dark, on a phone too. See [web/README.md](web/README.md).
- **Commands for a gateway that runs**: `speakmux status`, `stop` and `web`, each with help and examples.
  See [docs/commands.md](docs/commands.md).
- **`speakmux check-config`**, which checks a configuration file and prints what it will do. See
  [docs/configuration.md](docs/configuration.md).

[PROVIDERS.md](PROVIDERS.md) has the status of every capability of every provider. It is generated
from the provider manifests, which are compared with the compiled tests.

What does not exist yet:

- Running in the background, and setting up providers from the terminal. They are
  [planned](docs/plans/2026-12-24-m6e-command-line.md) and being built.
- Every other provider, and the local engines. A provider without a key cannot be configured.
- Release binaries and a Docker image.
- Speech in Hindi or Gujarati from every provider. Gemini and Gnani speak both. Groq's speech models
  list English and Arabic, so they refuse such text with `unsupported_language`. Aura-2 of Deepgram
  has no voice for either.
- Finding a language from words rather than from the script, and choosing a language for each
  sentence of a text. Hindi written in Latin letters is not found.
- Live transcription, outbound proxies and pass-through of provider-native APIs. Speech can be
  streamed, but no provider's adapter passes its audio on while the provider makes it yet: an app gets
  it in finished pieces.
- Changing `[server]`, `[admin]` and `[store]` from the web page. Those settings are changed in the
  file, and `listen`, the connection limits, `[admin]` and `[store]` take effect at the next start.

What is not verified:

- How speech in Hindi and Gujarati sounds. Gemini, on 2026-12-20, and Gnani, on 2026-12-21, answered
  a short sentence in each language with audio. The checks looked at whether audio came back, and for
  Gemini at its format and length, not at what it says. No record shows that a person listened to it
  or that it was transcribed back.
- Long text beyond one short check. On 2026-12-16 an English text of 240 characters was spoken by Groq
  in two pieces, and the joined audio, transcribed back, matched the text word for word. Longer texts
  and other languages have not been compared.
- The routing defaults (waits, cooldowns, the weight of the latency average). They are starting
  values and are not tuned against real traffic.

Groq returns speech as WAV only, so a request for another format is refused. Groq accepted a speaking
speed and ignored it when this was checked on 2026-12-11, so speakmux refuses a speed other than 1.0
for Groq.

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

Live transcription over a WebSocket is planned for v1. Realtime voice is planned after it.

## Project documents

- [PROVIDERS.md](PROVIDERS.md): the status of every provider, generated from the provider manifests.
- [CONTRIBUTING.md](CONTRIBUTING.md): how to set up, what to check, and how to send a change.
- [docs/design.md](docs/design.md): the v1 design.
- [docs/configuration.md](docs/configuration.md): every section and field of `config.toml`, and
  how to check a file.
- [docs/api.md](docs/api.md): every endpoint of the gateway, with examples, headers and errors.
- [docs/routing.md](docs/routing.md): what happens to a request in a chain, with examples.
- [docs/contributing/add-a-provider.md](docs/contributing/add-a-provider.md): how to add a provider.
- [docs/providers/](docs/providers/): one page for each provider.
- [docs/adr/README.md](docs/adr/README.md): the decision records.
- [KNOWN_ISSUES.md](KNOWN_ISSUES.md): limits we know of, and what a fix would need. A good place
  to start contributing.
- [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md): how we expect people to treat each other.
- [SECURITY.md](SECURITY.md): how to report a security problem.

## Contributing

Ideas and provider requests are welcome in issues. To change the code or the documents, read
[CONTRIBUTING.md](CONTRIBUTING.md) first.

## License

Apache-2.0. See [LICENSE](LICENSE).
