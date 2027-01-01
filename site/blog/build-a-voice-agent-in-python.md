---
title: Build a voice agent in Python: Whisper, Ollama and TTS
description: A voice agent in about 120 lines of Python: speech-to-text, a language model you choose and text-to-speech, all on your own computer. With measured delays.
date: 2027-01-01
order: 3
tried: Tried with speakmux 0.1.0 and Python 3.13 on Linux.
cover: talk
next: speech-to-text-and-tts-for-ai-agents, self-hosted-openai-compatible-tts-stt-servers
---

# Build a voice agent in Python that runs on your own computer

You speak, it listens, thinks and answers aloud. This one is a single file you can read in a few minutes, and every part of it can be swapped: the ears, the brain and the voice.

> **The short answer.** A conversation agent is three calls in a row: speech to text, a language model, text to speech. What makes it feel quick is speaking the first sentence while the model still writes the second.
>
> On four processor cores and no graphics card, our answer began about a second and a half after the question, not counting the language model.

## The three parts

| Part | Here | Could also be |
| --- | --- | --- |
| Ears | Whisper on your computer, through speakmux | Deepgram, Gemini, Groq, OpenAI or Gnani |
| Brain | Any model behind the chat completions API, such as one in Ollama | OpenAI, Groq, OpenRouter, LM Studio |
| Voice | Supertonic on your computer, through speakmux | Deepgram, Gemini, Groq or Gnani |

Both speech parts are behind one address, so changing them is a setting and not a change to the program.

## Get ready

[Install speakmux](../../docs/install.md), then fetch a model for each direction and make a key:

```sh
speakmux provider add local
speakmux model get whisper-base
speakmux model get supertonic-3
speakmux setup
speakmux key create talk
```

For the brain, install [Ollama](https://ollama.com) and fetch a small model. A small one answers sooner:

```sh
ollama pull llama3.2
```

And three Python packages. On Linux, `sounddevice` also needs PortAudio, which Debian and Ubuntu call `libportaudio2`:

```sh
pip install openai sounddevice numpy
```

## The program

Save it as `talk.py`:

```python
{{talk.py}}
```

Give it the key from `speakmux key create`, and talk:

```sh
export SPEAKMUX_KEY="smx_..."
python talk.py
```

In PowerShell the first line is `$env:SPEAKMUX_KEY = "smx_..."`. To use another brain, set `LLM_URL`, `LLM_KEY` and `LLM_MODEL`.

## Three decisions that matter

**Speak sentence by sentence.** `sentences()` cuts the answer at each full stop while the model is still writing. `reply()` has the next sentence spoken into memory while the one before it plays. Waiting for the whole answer would add its whole length to the silence.

**Tell the model that it is heard, not read.** Without the line about lists and symbols, language models answer in bullet points, and a voice reads the asterisks.

**Press to talk.** Enter starts and ends your turn. That leaves out the hardest part of a voice agent, which is to know when someone is done speaking, and it cannot be woken by its own voice.

## How long it takes

We played recordings into the program in place of a microphone, and counted from the end of the question to the first sound of the answer. The language model was a stand-in that began to answer at once, so add the time of yours.

| Speech to text | First question | Second question | What it heard of “Set a timer for twenty five minutes” |
| --- | --- | --- | --- |
| `whisper-base`, 208 MB, English only | 1.5 s | 1.6 to 1.7 s | “30 timer for 25 minutes” |
| `whisper-turbo`, 564 MB, about 100 languages | 2.8 to 3.0 s | 3.6 s | “Set the timer for 25 minutes” |

Measured on January 1, 2027, on Linux with four cores and no graphics card, three times each, with the models in memory. The very first question took up to 2.7 seconds with `whisper-base`, because the models load then. Two questions are not a benchmark: run it on your computer before you decide.

To try the larger model, fetch it and put its name in `hear()`: `model="local/whisper-turbo"`. To try a cloud service, add its key with `speakmux provider add deepgram` and use `deepgram/nova-3`, or make a [route with a backup](speech-to-text-and-tts-for-ai-agents.md#add-a-cloud-service-and-keep-the-local-one-as-a-backup).

## What this agent cannot do yet

- **You cannot interrupt it.** It finishes its answer first.
- **It does not notice a pause.** You end your turn by hand.
- **It does nothing but talk.** Looking things up or switching on a light needs tools, which the chat completions API has, but this program does not use.
- **It is for one person at one computer.** A phone line or a web page needs more around it.

## Coming next: the same inside speakmux

The next version of speakmux does most of this by itself. You name what listens, what thinks and what speaks:

```toml
[agents.assistant]
listen = "local/whisper-base"
speak = "local/supertonic-3"
voice = "female-1"
instructions = "You help the visitors of a museum."

[agents.assistant.llm]
base_url = "http://localhost:11434/v1"
model = "llama3.2"
```

It finds the pauses, lets you speak over the answer, and talks to apps with the messages of OpenAI’s Realtime API. **It is not in version 0.1.0.** We built it from the source, and with the same recording and the same stand-in for the language model its first sound came after 1.8 seconds, loading included. It has not been tried with a real language model yet. The [changelog](../../CHANGELOG.md) says when it is out.

## When something else fits better

- **Calls, rooms and many people at once.** [LiveKit Agents](https://docs.livekit.io/agents/) and [Pipecat](https://github.com/pipecat-ai/pipecat) are open-source frameworks made for that, with turn detection, interruptions and telephone lines.
- **The shortest silence.** A model that takes speech and answers with speech, such as those of OpenAI’s Realtime API, skips two of the three steps. You give up the choice of each part, and it does not run on your computer.
- **Everything in one program.** [LocalAI](https://localai.io) runs the language model as well, and joins it with speech. We compare it in [Self-hosted speech servers](self-hosted-openai-compatible-tts-stt-servers.md).
