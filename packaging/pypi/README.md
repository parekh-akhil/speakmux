# speakmux

**Every speech engine, one API.** speakmux is a self-hosted, OpenAI-compatible gateway for speech-to-text (STT) and
text-to-speech (TTS). It puts Deepgram, Gemini, Groq, OpenAI and Whisper on your own computer behind one API, and when
one is down, the next one answers.

```sh
uv tool install speakmux    # or: pipx install speakmux
speakmux setup
```

`setup` asks for a provider and its key, or downloads a model that needs none, and starts the gateway. Then use it with
OpenAI's own package:

```python
from openai import OpenAI

client = OpenAI(base_url="http://127.0.0.1:8080/v1", api_key="smx_...")

with open("recording.wav", "rb") as audio:
    print(client.audio.transcriptions.create(model="default-stt", file=audio).text)
```

- Website and guides: [speakmux.com](https://speakmux.com/)
- Source, issues and releases: [github.com/parekh-akhil/speakmux](https://github.com/parekh-akhil/speakmux)

## What this package is

speakmux is one program, written in Rust. This package has that program in it, the same file as in the release on
GitHub, and no Python code: there is nothing to import.

It runs on 64-bit Windows 10, macOS 11, and Linux with glibc 2.35, or newer. `uvx speakmux` is good for a look. To
keep the gateway running in the background or start it at sign-in, install it as above: the folder that `uvx` uses is
a cache, and may be emptied.

**To update it**, stop it first, because Windows does not replace a program that runs: `speakmux stop`, then
`uv tool upgrade speakmux` or `pipx upgrade speakmux`, then `speakmux start`.

**To remove it:** `speakmux autostart off`, `speakmux stop`, and `uv tool uninstall speakmux` or
`pipx uninstall speakmux`. Your settings are in `~/.speakmux`.

Apache 2.0.
