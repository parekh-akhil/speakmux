---
title: Self-hosted OpenAI-compatible TTS and STT servers
description: Speaches, Kokoro-FastAPI, LocalAI and speakmux compared: which one speaks, which one listens, languages, formats, graphics cards and live conversations.
date: 2027-01-01
order: 5
tried: speakmux 0.1.0 was run. The others were compared from their own pages.
cover: house
next: openai-tts-1-alternatives, build-a-voice-agent-in-python
---

# Self-hosted speech servers that speak OpenAI’s format

Your app uses OpenAI’s library, and the recordings should stay in the house. Four open-source servers take the same requests. They differ in what they run and how much you have to look after.

> **The short answer.**
>
> - **Only a good voice:** Kokoro-FastAPI.
> - **Both directions on a graphics card, with any Whisper model:** Speaches.
> - **Chat, pictures and speech from one server:** LocalAI.
> - **Both directions on an ordinary computer, with a cloud service as a backup or the other way round:** speakmux.

## Side by side

speakmux is our project. Its column is what we ran; the others are from the projects’ own pages, read on January 1, 2027.

| | Speaches | Kokoro-FastAPI | LocalAI | speakmux |
| --- | --- | --- | --- | --- |
| Speech to text | faster-whisper models | No | whisper.cpp, Parakeet, WhisperX and more | Whisper, Omnilingual |
| Text to speech | Kokoro, Piper | Kokoro | Piper, Qwen3-TTS, Fish Speech and more | Supertonic |
| Uses a graphics card | Yes, NVIDIA | Yes, NVIDIA and Apple | Yes, and works without | No, processor only |
| MP3 from its own model | Yes | Yes, and Opus, AAC and FLAC | Yes, with ffmpeg | No, WAV and PCM |
| Live conversation | Yes, with a language model beside it | No, it only speaks | Yes, with its own language model | In the next version |
| Cloud services behind the same address | None described | None described | None described | Deepgram, Gemini, Groq, Gnani, OpenAI |
| Starts with | Docker or Python | Docker or Python | One program or Docker | One program or Docker |
| Licence | MIT | Apache 2.0 | MIT | Apache 2.0 |

The models have licences of their own. Read them before you earn money with a voice.

## Kokoro-FastAPI: one thing, done well

It wraps the Kokoro model with its voices for English, Spanish, French, Hindi, Italian, Japanese, Brazilian Portuguese and Mandarin. You can mix two voices, get the time of each word, write a dialogue with several speakers and stream the sound. It starts with one line:

```sh
docker run -p 8880:8880 ghcr.io/remsky/kokoro-fastapi-cpu:latest
```

It does not listen. For transcription you need a second server. [Its page](https://github.com/remsky/Kokoro-FastAPI)

## Speaches: Ollama for speech

That is how the project describes its aim. It loads a model when a request asks for it and lets it go later, sends a transcript while it is still at work, and has a realtime mode. Its [guide to that mode](https://speaches.ai/usage/realtime-api) is frank: real-time speed needs an NVIDIA card, and two messages that handle interruptions are missing.

It is the natural choice if you have such a card and want to pick among many Whisper models. [Its page](https://github.com/speaches-ai/speaches)

## LocalAI: the whole house

It runs language models, pictures, video and speech behind one address, and a graphics card is not required. For speech alone it has the longest list of engines here, [voices made from a recording](https://localai.io/docs/models/capabilities/audio/text-to-audio/), and labels for who is speaking. Its [realtime API](https://localai.io/docs/api/openai-realtime/) joins listening, thinking and speaking on your own machine, also for a browser.

The price is choice: you pick engines and models and write their settings. If you want the language model on the same server, that is worth it. [Its page](https://github.com/mudler/LocalAI)

## speakmux: a gateway that can also do it alone

speakmux comes from the other side. It is a gateway for speech services, with a few models built in so that it can work without any:

```sh
speakmux provider add local
speakmux model get whisper-turbo
speakmux model get supertonic-3
speakmux setup
```

We ran it on Linux with four cores and no graphics card:

- The program is a download of 22 MB. The gateway itself took 44 MB of memory, without the models.
- It spoke “Your order has shipped. It arrives on Thursday.” in 1.1 to 1.8 seconds.
- `whisper-turbo` wrote down 12.6 seconds of speech in 4.5 seconds, and took 1.5 GB while it did.
- With a cloud service first and the local model second, it answered on its own when the service could not be reached.

It has fewer models than the others, it does not use a graphics card, and it is young: the first release was on December 30, 2026. [Which models suit which language](../../docs/providers/local.md)

## Put a gateway in front of one of them

speakmux can also use a server of yours as one of its services. Then your app keeps one address, and a cloud service can stand in when the server is off:

```toml
[providers.kokoro]
kind = "openai_compatible"
base_url = "http://127.0.0.1:8880/v1"
credentials = ["env:KOKORO_KEY"]
tts_models = ["kokoro"]
```

This is built and its code is tested, but **nobody has reported on it with Kokoro-FastAPI or Speaches yet**. If you try it, [tell us how it went](https://github.com/parekh-akhil/speakmux/issues/new/choose).

## How to choose

1. **Do you need both directions?** If you only need a voice, take Kokoro-FastAPI and stop here.
2. **Is there an NVIDIA card in the server?** If so, Speaches or LocalAI will use it. If not, try speakmux or the processor image of the others, with your own recordings.
3. **Which languages?** A model that is excellent in English may not know yours. Look at its list, then listen: a list says nothing about how good it is.
4. **What happens when the server is off?** If the answer is “nothing may stop”, you want a second service behind the same address.

Whichever you take, your app changes only its address, its key and the names of the model and the voice. So the choice is easy to undo.
