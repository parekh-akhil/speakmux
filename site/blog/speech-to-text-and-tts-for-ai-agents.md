---
title: Speech-to-text and TTS for Claude Code, Codex and others
description: One prompt lets your AI coding agent set up speech-to-text and text-to-speech on your computer, then transcribe, read aloud and add voice to your app.
date: 2027-01-01
order: 2
tried: The commands were run with speakmux 0.1.0 on Linux.
cover: agent
next: build-a-voice-agent-in-python, openai-tts-1-alternatives
---

# Give your AI agent speech-to-text and text-to-speech

Claude Code, Codex and Gemini CLI can write your app, but they cannot listen to a recording or make a sound. One prompt changes that, and it can run on your own computer, without an account anywhere.

> **The short answer.** Paste the prompt below into your agent. It installs speakmux, a small open-source program, and a speech model each way. From then on you can say “write down this recording”, “read this page to me” or “add voice to my app”.
>
> It is free with local models, and the agent asks before it installs anything.

## Two things people mean by voice

- **Talking to the agent.** You dictate, and words land in the prompt. Claude Code has `/voice` for that, and Codex has dictation in its desktop app. If this is what you want, [start there](https://flaviocopes.com/ai-glossary/voice-mode/).
- **Giving the agent speech as a tool.** It gets a recording and gives you text, or gets text and gives you a sound file. It can also build these two into your own app. This post is about that.

## Let the agent do the setup

Your agent needs a terminal on your computer. Give it this:

```text
{{prompt}}
```

The address in it names a release, so the instructions do not change after you have read them. They are [in the docs](../../skills/speakmux/SKILL.md), word for word.

The agent asks whether speech should be made on your own computer or by a service you have a key for. Then it shows a plan with sizes and licences, and waits for your yes.

## What it runs

You can also type this yourself. It is the local way, without a key:

```sh
curl -fsSL https://github.com/parekh-akhil/speakmux/releases/latest/download/install.sh | sh
speakmux provider add local
speakmux model get whisper-base
speakmux model get supertonic-3
speakmux setup
```

`whisper-base` writes English down and is a download of 208 MB. `supertonic-3` speaks, and is 129 MB. For other languages take `whisper-turbo`, 564 MB, which knows about 100.

Then a first sentence, there and back:

```sh
speakmux say "Hello from speakmux." --out hello.wav
speakmux transcribe hello.wav
```

On a Linux computer with four cores and no graphics card, the first took 1.4 seconds and the second 0.9:

```text
Saved hello.wav. local/supertonic-3 answered in 1391 ms, at no cost.
Hello from speakmux
local/whisper-base answered in 880 ms, at no cost.
```

## Make it stay

The prompt sets speakmux up once. The **skill** teaches the agent to use it every time, in any project. With Node.js:

```sh
npx skills add parekh-akhil/speakmux --global
```

It is a folder of plain instructions in the open [Agent Skills](https://agentskills.io) format. In our tests Claude Code, Codex, Gemini CLI and OpenCode found it. Cursor and GitHub Copilot should, by their documentation; we have not tried them. [Your AI agent](../../docs/agents.md) has the way without Node.js.

Now you can ask in your own words:

- “Write down `interview.mp3` and list the open questions.”
- “Read the release notes to me, in a file I can play on my phone.”
- “Add a button to this page that reads the article aloud.”

## Add voice to your app

speakmux answers in the format of OpenAI’s audio API, so the agent can use the library it already knows. Three values are different:

```python
from openai import OpenAI

client = OpenAI(base_url="http://127.0.0.1:8080/v1", api_key="smx_...")

text = client.audio.transcriptions.create(
    model="default-stt", file=open("question.wav", "rb")
).text

client.audio.speech.create(
    model="default-tts", voice="default", input="Here is your answer."
).write_to_file("answer.wav")
```

`speakmux key create my-app` makes the key. To build a whole conversation from these two calls, go on with [Build a voice agent in Python](build-a-voice-agent-in-python.md).

## Add a cloud service, and keep the local one as a backup

A cloud model is often better with accents and noise, and quicker on a slow computer. Add its key yourself, in your own terminal and never in the chat:

```sh
speakmux provider add groq
```

Then make a route that tries Groq first and your computer second. This goes into `~/.speakmux/config.toml`, or onto the page **Routes** that `speakmux web` opens:

```toml
[chains.listen]
kind = "stt"
deadline_ms = 30000

[[chains.listen.steps]]
targets = ["groq/whisper-large-v3-turbo"]

[[chains.listen.steps]]
targets = ["local/whisper-turbo"]
```

To see it fail, we cut the connection to Groq and sent a recording to `listen`. The app got its text all the same. The headers say what happened:

```text
x-speakmux-attempts: groq/whisper-large-v3-turbo provider_error x2, local/whisper-turbo ok
x-speakmux-latency-ms: 2453
```

## What goes wrong

- **Voice notes from a phone.** They are often M4A or Opus, which the local models do not read. The skill tells the agent to convert a copy with `ffmpeg`.
- **Small models mishear.** `whisper-base` turned “Set a timer for twenty five minutes” into “30 timer for 25 minutes”. `whisper-turbo` got it right. Tell the agent which one to use when a word matters.
- **A sandbox.** Some agents run commands where `127.0.0.1` cannot be reached, and say that speakmux is not running. Allow the command to run outside it.
- **Instructions are not a lock.** The skill tells the agent to ask first and never to touch your keys. Leave the agent’s own permission prompts on as well.

## When something else fits better

- **You only want to hear when the agent is done.** [Heard](https://github.com/heardlabs/heard) reads progress aloud for Claude Code and Codex on macOS, and does just that.
- **Your agent runs in a browser chat.** Without a terminal on your computer it cannot use speakmux.
- **You want live dictation into the prompt.** Use the agent’s own voice mode.
