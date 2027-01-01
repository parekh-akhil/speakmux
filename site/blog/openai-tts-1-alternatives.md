---
title: OpenAI tts-1 alternatives after January 6, 2027
description: OpenAI turns off tts-1, tts-1-hd and gpt-4o-mini-tts on January 6, 2027. Five replacements compared, and one that keeps model="tts-1" in your code.
date: 2027-01-01
order: 1
tried: Tried with speakmux 0.1.0 and OpenAI’s Python library 3.77.0.
cover: silence
next: self-hosted-openai-compatible-tts-stt-servers, litellm-vs-openrouter-vs-bifrost-speech
---

# OpenAI turns off tts-1 on January 6. What can replace it?

The model OpenAI names instead does not work on the address your app calls today. Here are the ways out, what each one changes in your code, and one that leaves `model="tts-1"` where it is.

> **The short answer.** If your app sends text and gets a sound file back, choose something that answers on `/v1/audio/speech`: a vendor with a route in OpenAI’s format, an open model on your own server, or a gateway with several of them behind it. If your app holds live conversations, look at OpenAI’s Realtime API first.
>
> Test it before January 6, 2027. After that day, requests to the old models fail.

## What stops, and when

These are the dates on [OpenAI’s deprecations page](https://developers.openai.com/api/docs/deprecations), read on January 1, 2027:

| Model | Stops on | OpenAI suggests |
| --- | --- | --- |
| `tts-1`, `tts-1-hd`, `gpt-4o-mini-tts` | January 6, 2027 | `gpt-realtime-2.1-mini` |
| `whisper-1`, `gpt-4o-transcribe`, `gpt-4o-mini-transcribe` | February 26, 2027 | `gpt-transcribe` or `gpt-live-transcribe` |

The first line is the awkward one. [OpenAI’s own guide](https://developers.openai.com/api/docs/guides/text-to-speech) says that `gpt-realtime-2.1-mini` is not a supported model for `/v1/audio/speech`. A new model name is not enough: you move from one request to a session of the Realtime API.

## Five ways out

`tts-1` cost $15 for a million characters. The prices below are for the same amount of text unless they say otherwise.

| Choice | What changes in your code | Price | Choose it when |
| --- | --- | --- | --- |
| OpenAI’s Realtime API | A session in place of a request, and some voices | $20 for a million tokens of sound | You build live conversations, or have to stay with OpenAI |
| A vendor with OpenAI’s format, such as AssemblyAI | Address, key, model and voice | AssemblyAI: $15 | You want one hosted service and a small change |
| A vendor with its own API, such as ElevenLabs or Cartesia | The client library and the request | See the vendor | You want one particular voice more than a small change |
| An open model on your server, such as [Kokoro-FastAPI](https://github.com/remsky/Kokoro-FastAPI) | Address, model and voice | Your server | You have a server to look after, and one of its languages is yours |
| A gateway on your server, such as speakmux | Address and key | The service behind it: Deepgram $30, Groq $22, a local model nothing | You want to change services later without touching the app, or have a second one for bad days |

Gemini speaks too, and its paid prices doubled on January 1, 2027: `gemini-3.8-flash-tts` now costs $18 for a million tokens of sound, by [Google’s price list](https://aistudio.google.com/docs/pricing).

speakmux is our project, so weigh the last row with that in mind. [When something else fits better](#when-something-else-fits-better) says where it is the wrong choice.

## Keep `model="tts-1"` in your code

speakmux answers on `/v1/audio/speech`, and a route in it can have any name. So we give one the name `tts-1`, and give the voices of the new service the old voices’ names. Your app then needs a new address and a new key, and nothing else.

### With a model on your own computer

This costs nothing and needs no account. [Install speakmux](../../docs/install.md), then:

```sh
speakmux provider add local
speakmux model get supertonic-3
speakmux setup
speakmux key create my-app
```

The model is a download of 129 MB. It speaks 31 languages by its makers’ account; we have tried English and Hindi. Its licence asks that people who hear it are told that a machine speaks.

Now add this to `~/.speakmux/config.toml`, and run `speakmux restart`:

```toml
[chains.tts-1]
kind = "tts"
deadline_ms = 60000
default_voice = "alloy"

[[chains.tts-1.steps]]
targets = ["local/supertonic-3"]

[voices.aliases.alloy]
"local/supertonic-3" = "female-1"

[voices.aliases.onyx]
"local/supertonic-3" = "male-1"
```

The app keeps its model and its voices:

```python
from openai import OpenAI

client = OpenAI(
    base_url="http://127.0.0.1:8080/v1",
    api_key="smx_...",  # the key that `speakmux key create` printed
)
speech = client.audio.speech.create(
    model="tts-1",
    voice="alloy",
    input="Your order has shipped. It arrives on Thursday.",
)
speech.write_to_file("shipped.wav")
```

We ran exactly this with both voices, and had Whisper write the two files down again. It got every word.

Add an alias for each voice your app uses. We asked for `nova` without one and got a 400, with a message that says where the voices are listed.

### With Deepgram, for MP3

OpenAI sends MP3 unless you ask for something else. speakmux sends WAV, because several services have no MP3. The local model cannot make MP3 at all: we asked for it and got a 400. Deepgram and Gnani can.

Add the key with `speakmux provider add deepgram`, then:

```toml
[server]
listen = "127.0.0.1:8080"
default_speech_format = "mp3"

[chains.tts-1]
kind = "tts"
deadline_ms = 30000

[[chains.tts-1.steps]]
targets = ["deepgram/aura-2"]

[voices.aliases.alloy]
"deepgram/aura-2" = "thalia-en"
```

speakmux accepts these settings. We have not made paid calls with them for this post.

## What will be different

- **The voice.** `alloy` is now only a name. Listen before you ship: the web page of speakmux plays up to three services side by side.
- **The file.** Code that saves the answer as `speech.mp3` still runs with WAV inside it. Name `response_format` in the request if anything after it depends on the format.
- **Long texts.** speakmux cuts a long text and joins the sound for WAV and PCM. As MP3, a text over the limit of the service is refused; for Deepgram that is 2,000 characters.
- **`instructions` and `speed`.** Not every service has them. An answer that left `instructions` out says so in the header `X-Speakmux-Ignored`.
- **The bill.** You pay the service directly, on your own key.

## Do whisper-1 in the same hour

It stops seven weeks later, and the same trick works. This route answers `model="whisper-1"` with Whisper on your own computer. We ran it with the files from above:

```toml
[chains.whisper-1]
kind = "stt"
deadline_ms = 60000

[[chains.whisper-1.steps]]
targets = ["local/whisper-turbo"]
```

`speakmux model get whisper-turbo` fetches the model, 564 MB. It reads WAV, MP3, FLAC and Ogg Vorbis, not M4A or WebM.

## When something else fits better

- **You run nothing yourself and want to keep it so.** A gateway is one more program to look after. A hosted service in OpenAI’s format is less work.
- **You need speech within a conversation.** A session that is already open, as in the Realtime API or a vendor’s WebSocket, saves time on every sentence.
- **You need MP3 from a model on your own server.** Kokoro-FastAPI makes MP3, Opus and AAC by itself.
- **You need it to have proved itself for years.** speakmux had its first release on December 30, 2026, and one person maintains it.

## Sources

Read on January 1, 2027: OpenAI’s [deprecations](https://developers.openai.com/api/docs/deprecations) and [speech guide](https://developers.openai.com/api/docs/guides/text-to-speech); prices of `tts-1` and the Realtime model as [reported by MIXED News](https://mixed-news.com/en/openai-tts-replacement-gpt-realtime-2-1-mini-audio-speech-not-supported/) from OpenAI’s model pages; [AssemblyAI’s comparison](https://www.assemblyai.com/blog/openai-tts-alternatives), for its own price and for which vendors have a route in OpenAI’s format; [Deepgram’s](https://deepgram.com/pricing.md), [Groq’s](https://console.groq.com/docs/model/canopylabs/orpheus-v1-english) and [Google’s](https://aistudio.google.com/docs/pricing) prices.
