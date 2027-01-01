---
title: LiteLLM vs OpenRouter vs Bifrost for STT and TTS
description: Which gateway for speech-to-text and text-to-speech? LiteLLM, OpenRouter, Bifrost and speakmux compared on vendors, fallback, local models and cost.
date: 2027-01-01
order: 4
tried: The others were compared from their own documentation, not run.
cover: routes
next: self-hosted-openai-compatible-tts-stt-servers, openai-tts-1-alternatives
---

# LiteLLM, OpenRouter, Bifrost or speakmux for speech?

All four put many services behind one address. Three of them were made for chat and carry speech too. The fourth does only speech, and it is ours, so we say first where the others win.

> **The short answer.**
>
> - **Mostly chat, and some speech:** LiteLLM or Bifrost, on your own server.
> - **No server, one bill:** OpenRouter.
> - **Mostly speech, with models on your own computer and a backup when a service fails:** speakmux.

## Side by side

From each project’s own pages, read on January 1, 2027:

| | LiteLLM | OpenRouter | Bifrost | speakmux |
| --- | --- | --- | --- | --- |
| Made for | Every kind of AI model | Every kind of AI model | Every kind of AI model | Speech only |
| Where it runs | Your server | Theirs | Your server | Your server or computer |
| Speech to text | OpenAI, Azure, Google, Deepgram, Groq, Mistral, Fireworks, Gnani and others | OpenAI, Google, Groq and others | 12 services, with ElevenLabs, Soniox, Mistral and vLLM | Deepgram, Gemini, Gnani, Groq, OpenAI, and models on your computer |
| Text to speech | OpenAI, Azure, Google, AWS Polly, ElevenLabs, MiniMax, Mistral and others | OpenAI, Google, Mistral, MiniMax and others | 10 services, with ElevenLabs, MiniMax, Soniox and Sarvam | Deepgram, Gemini, Gnani, Groq, and models on your computer |
| Another service when one fails | Yes | Not described for speech | Yes | Yes |
| Speech models inside the program | None listed | No | None listed | Five in 0.1.0 |
| You pay | The services | The services, and 5.5% on credits bought by card | The services | The services |

speakmux has the shortest list of vendors. ElevenLabs, AssemblyAI and others are planned for it and do not work yet; [the status page](../../PROVIDERS.md) is kept honest about that.

## LiteLLM

The widest choice here, and the one to take when speech is a part of a larger application. Its [transcription](https://docs.litellm.ai/docs/audio_transcription) and [speech](https://docs.litellm.ai/docs/text_to_speech) pages promise fallback, load balancing and cost tracking between supported models. It also passes on [realtime voice](https://docs.litellm.ai/docs/voice) sessions from OpenAI, Azure, xAI, Gemini, Vertex AI and Bedrock.

What its speech pages do not offer is a speech model of its own: the recording goes to a service, or to a speech server that you run beside it. Voice names are the vendor’s. Only for Gemini do the pages describe a translation from OpenAI’s names, such as `alloy`.

**Take it when** you already have it for chat, or need a vendor only it has.

## OpenRouter

Nothing to install, one key and one bill. Speech came in [May 2026](https://openrouter.ai/blog/announcements/announcing-audio-apis), and OpenAI’s library works with its address. There is no surcharge on the price of a model; buying credits by card [costs 5.5%](https://openrouter.ai/docs/faq).

For speech it gives you less say than for chat. Its guides say that the preferences `order`, `only` and `ignore` are not applied to [transcription](https://openrouter.ai/docs/guides/overview/multimodal/stt) or [speech](https://openrouter.ai/docs/guides/overview/multimodal/tts) requests. A file sent the way OpenAI’s library sends it may have 25 MB.

**Take it when** you don’t want to run a server and your recordings may pass through one more company.

## Bifrost

A gateway in Go with a web page, fallback and, like speakmux, an Apache 2.0 licence. Its [table of providers](https://docs.getbifrost.ai/providers/supported-providers/overview) marks ten for speech and twelve for transcription. Deepgram is not in the table. Of the self-hosted engines, it lists vLLM for transcription and none for speech.

**Take it when** you want a gateway for chat that also reaches ElevenLabs, Soniox, MiniMax or Sarvam for voice.

## speakmux

It does less, and only for speech:

- **Models inside the program.** Whisper and Omnilingual write down, Supertonic speaks, with no second server. That also makes a route possible that ends on your own computer when every service is down.
- **One voice name for all.** `narrator` can be one voice at Deepgram, another at Gemini and a third one on your computer, so a change of service does not break the request.
- **A route for each language,** found from the letters of the text for 22 scripts.
- **A page to listen and compare.** Up to three services side by side, with time and cost.

We tried the fallback for this post. With Groq out of reach, a route went on to Whisper on the same computer and answered in 2.5 seconds, and its headers named both.

What it lacks: chat, of course; most vendors; spending limits; and years of use. Its first release was on December 30, 2026.

**Take it when** speech is the point of your app, some of it must stay on your own machines, or you want to hear three vendors before you choose one.

## Using two of them

They don’t exclude each other. An app can send chat to LiteLLM and speech to speakmux, with OpenAI’s library for both:

```python
from openai import OpenAI

chat = OpenAI(base_url="http://127.0.0.1:4000", api_key="your LiteLLM key")
speech = OpenAI(base_url="http://127.0.0.1:8080/v1", api_key="your speakmux key")
```

For us that is also the honest advice: if you have a gateway that works for chat, keep it.

## Something wrong?

These projects change every week. If a line here is out of date or unfair to one of them, [tell us in an issue](https://github.com/parekh-akhil/speakmux/issues/new/choose), and we will correct it with the date.
