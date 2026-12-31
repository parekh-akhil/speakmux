# speakmux

[![CI](https://github.com/parekh-akhil/speakmux/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/parekh-akhil/speakmux/actions/workflows/ci.yml?query=branch%3Amain)
[![Release](https://img.shields.io/github/v/release/parekh-akhil/speakmux)](https://github.com/parekh-akhil/speakmux/releases/latest)
[![Licence](https://img.shields.io/github/license/parekh-akhil/speakmux)](LICENSE)

**Every speech engine, one API.**

speakmux is a self-hosted, OpenAI-compatible gateway for speech-to-text (STT, ASR) and text-to-speech (TTS).
It puts cloud and local speech engines behind one API, so you switch provider by changing configuration,
not code. The website, with all the guides, is [speakmux.com](https://speakmux.com/).

- **One API for speech-to-text (STT, ASR) and text-to-speech (TTS).** OpenAI's SDKs work after a change of the
  base URL and the key. Speech is streamed while it is made, and live transcription works over a WebSocket.
- **Routes with fallback** between Deepgram, Gemini, Groq, OpenAI and local Whisper. When one is down, out of
  quota or does not know the language, the next one answers.
- **Voice agents.** Give a route that listens, a route that speaks and a language model of your choice, and talk with
  it on the web page or over a WebSocket.
- **Speech on your own computer.** Whisper, Parakeet, Omnilingual, Supertonic and Paradee run inside speakmux, with no
  account, no network and no cost.
- **A web page to try, compare and manage it**, with every request and what it cost.
- **Your own keys.** speakmux never shares or resells provider access.
- **One program.** Written in Rust, with the web page inside. No database server, no runtime, nothing else to install.

![Home of the web page](web/e2e/__screenshots__/visual.spec.ts/home-desktop-light.png)

## Quick start

**1. Install it.** On Linux and macOS:

```sh
curl -fsSL https://github.com/parekh-akhil/speakmux/releases/latest/download/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://github.com/parekh-akhil/speakmux/releases/latest/download/install.ps1 | iex
```

[docs/install.md](docs/install.md) says what these do, and has the steps by hand and for a build from source.
[docs/docker.md](docs/docker.md) runs it in Docker.

Or let your AI agent do it: [docs/agents.md](docs/agents.md) has the prompt for it, and the speakmux skill, with which
agents such as Claude Code, Codex and Gemini CLI speak and transcribe for you.

**2. Set it up**, from any folder:

```sh
speakmux setup
```

It asks for a provider and its key, tests the key at no cost, or downloads a model that needs none. It makes the
routes `default-stt` and `default-tts` and a key for your app, and starts the gateway in the background. It ends
with the address, the models and your app's key.

**3. Use it** from your project, with any OpenAI SDK:

```python
from openai import OpenAI

client = OpenAI(base_url="http://127.0.0.1:8080/v1", api_key="smx_...")
speech = client.audio.speech.create(model="default-tts", voice="default", input="Hello from speakmux.")
speech.write_to_file("hello.wav")
print(client.audio.transcriptions.create(model="default-stt", file=open("hello.wav", "rb")).text)
```

or with `curl`:

```sh
curl http://127.0.0.1:8080/v1/audio/transcriptions \
  -H "Authorization: Bearer smx_..." -F file=@hello.wav -F model=default-stt
```

From then on:

| Command | What it does |
| --- | --- |
| `speakmux status` | Says whether it runs, where, and whether anything is wrong |
| `speakmux stop`, `start`, `restart` | Stops and starts it |
| `speakmux web` | Opens the web page: **Speak** and **Listen** to try it, **Services** and **Routes** to change it, **Usage** for the cost |
| `speakmux say "Hello" --out hello.wav`, `transcribe hello.wav` | Tries it from the terminal. Paid calls, unless a model on your computer answers |
| `speakmux usage` | Shows what you used and what it cost |
| `speakmux provider add` | Adds another provider. In a route it answers when the first one cannot |
| `speakmux model get` | Downloads a speech model that runs on your computer |
| `speakmux voice clone Asha --file asha.wav` | Makes a voice from a recording of someone who agreed, with [Gnani](docs/providers/gnani.md#cloned-voices) |
| `speakmux key create my-other-app` | Makes a key for another app |
| `speakmux autostart on` | Starts it each time you sign in |
| `speakmux help` | Lists every command; `help` works after each of them too |

## Providers

| Provider | Speech to text | Text to speech | Live transcription |
| --- | --- | --- | --- |
| [This computer](docs/providers/local.md): Whisper, Parakeet, Omnilingual, Supertonic, Paradee | Yes | Yes | |
| [Deepgram](docs/providers/deepgram.md) | Yes | Yes | Yes |
| [Gemini](docs/providers/gemini.md) | Yes | Yes | Yes |
| [Gnani](docs/providers/gnani.md) | Yes | Yes | Yes |
| [Groq](docs/providers/groq.md) | Yes | Yes | |
| [OpenAI](docs/providers/openai.md) | Yes | No: OpenAI ends its speech endpoint on 2027-01-06 | Not tried with OpenAI yet |
| [Sarvam](docs/providers/sarvam.md) | Built, not tried with Sarvam yet | The same | |
| [Any server with OpenAI's audio format](docs/providers/openai_compatible.md) | Built, not tried with a self-hosted server yet | The same | |

Which languages work depends on the provider and the model; the page of each says what it lists and what was
tried. [PROVIDERS.md](PROVIDERS.md) has the status of every capability. It is generated from files that the tests
hold to the code, and nothing is marked done there without a run against the provider itself.

Next are Cloudflare Workers AI, AssemblyAI, ElevenLabs, MiniMax, Soniox, xAI and YourVoic. A provider you
miss can be [asked for](https://github.com/parekh-akhil/speakmux/issues/new/choose) or
[added](docs/contributing/add-a-provider.md).

## Status

This is an early release, and one person maintains it. While the version begins with 0, a new second number may
change the settings or the API; the [changelog](CHANGELOG.md) says how. [KNOWN_ISSUES.md](KNOWN_ISSUES.md) lists
what does not work yet.

By default only programs on your own computer reach the gateway. Read
[Before you expose the gateway to a network](docs/configuration.md#before-you-expose-the-gateway-to-a-network)
before you let others in.

After this release come more providers.

## Without the setup

Your settings are in `config.toml` in the folder `.speakmux` in your home folder. You can also write a file of your
own and run the gateway in a terminal, as on a server. This one names two environment variables and holds no key:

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

```sh
export SPEAKMUX_GATEWAY_KEY="a-long-random-text"
export GROQ_API_KEY="your-groq-key"
speakmux check-config --config config.toml
speakmux serve --config config.toml
```

`serve` runs until Ctrl+C. A request names the route `default-stt`, or any model of a provider without a route,
such as `groq/whisper-large-v3-turbo`:

```sh
curl http://127.0.0.1:8080/v1/audio/transcriptions \
  -H "Authorization: Bearer $SPEAKMUX_GATEWAY_KEY" \
  -F file=@recording.wav \
  -F model=groq/whisper-large-v3-turbo
```

## Documentation

- [Install](docs/install.md), and [with Docker](docs/docker.md): every system, updates and removal.
- [AI agents](docs/agents.md): let your agent install speakmux and use it.
- [Commands](docs/commands.md) and [the web page](docs/dashboard.md).
- [API](docs/api.md): every endpoint, with examples, headers and errors.
- [Configuration](docs/configuration.md): every section and field of `config.toml`.
- [Routes](docs/routing.md): what happens to a request, with examples.
- [Providers](docs/providers/): one page for each, and [speech on this computer](docs/providers/local.md).
- [Proxies](docs/proxies.md) and [pass-through](docs/pass-through.md) of a provider's own API.
- [Monitoring](docs/monitoring.md): requests, errors, delays and cost in Prometheus, Grafana or OpenTelemetry.
- [Usage counts](docs/telemetry.md) for the project: off unless you turn them on, with everything they say.
- [Known issues](KNOWN_ISSUES.md) and the [changelog](CHANGELOG.md).
- [The design](docs/design.md) and the [decision records](docs/adr/README.md).

## Contributing

Ideas, bug reports and provider requests are welcome in issues. To change the code or the documents, read
[CONTRIBUTING.md](CONTRIBUTING.md) first; [KNOWN_ISSUES.md](KNOWN_ISSUES.md) is a good place to start. Take part under
the [code of conduct](CODE_OF_CONDUCT.md), and report a security problem [in private](SECURITY.md).

## Licence

Apache-2.0. See [LICENSE](LICENSE). Each download lists the software it is made with and its licences.
