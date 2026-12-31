# speakmux

**Every speech engine, one API.** speakmux is a self-hosted, OpenAI-compatible gateway for speech-to-text (STT) and
text-to-speech (TTS). It puts Deepgram, Gemini, Groq, OpenAI and Whisper on your own computer behind one API, and when
one is down, the next one answers.

```sh
npm install --global speakmux
speakmux setup
```

`setup` asks for a provider and its key, or downloads a model that needs none, and starts the gateway. Then use it with
any OpenAI SDK:

```js
import OpenAI from 'openai';

const client = new OpenAI({ baseURL: 'http://127.0.0.1:8080/v1', apiKey: 'smx_...' });
```

- Website and guides: [speakmux.com](https://speakmux.com/)
- Source, issues and releases: [github.com/parekh-akhil/speakmux](https://github.com/parekh-akhil/speakmux)

## What this package does

speakmux is one program, written in Rust. This package has no code of the gateway: the first time you run `speakmux`, it
downloads the program for your system from the release of the same version on GitHub, compares it with the checksum that
is in this package, and starts it. Nothing runs while npm installs it.

The program is kept in `~/.local/share/speakmux-npm`, or `%LOCALAPPDATA%\speakmux-npm` on Windows. It runs on Windows
10, macOS 11, and Linux with glibc 2.35, or newer. For the smaller build without speech models of its own, set
`SPEAKMUX_LITE=1` each time you run it.

**After an update**, run `speakmux restart`, and `speakmux autostart on` if it starts at sign-in, so that both use the
new version.

**To remove it:** `speakmux stop`, `speakmux autostart off`, `npm uninstall --global speakmux`, and delete that folder.
Your settings are in `~/.speakmux`.

Apache 2.0.
