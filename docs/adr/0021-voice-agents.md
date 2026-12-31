# 0021. Voice agents from the routes there are and a language model of your choice

## Status

Accepted, 2026-12-31. Built, and tested with stand-ins for the services and the language model. Not tried with real ones yet.

## Context

The gateway hears and speaks, but an app that wants a conversation has to join the two, find the pauses, ask a language
model and stop when it is interrupted. Every such app builds that again.

There are two ways to a voice agent. A service can take speech and answer with speech by itself, as OpenAI's and Google's
do. Or three steps can be joined: speech to text, a language model, text to speech.

## Decision

### 1. Three steps, with the routes there are

An agent names a chain or a model that listens and one that speaks. Fallback, voices, languages, proxies and the
usage log work as they do for any request, and an agent can run on one computer without a network. A service that
answers speech with speech is quicker and hears the tone of a voice, but it is one vendor's, and few speak the languages
of India well.

### 2. A language model behind the chat completions API

The owner chooses it (the owner's choice, 2026-12-31). `base_url`, `model` and a key are enough for OpenAI, Groq,
OpenRouter, Ollama, LM Studio and most others. It is part of the agent and not a provider: the gateway offers no
language model to apps, and `PROVIDERS.md` stays a list of speech services.

### 3. The messages of OpenAI's Realtime API

`GET /v1/realtime?model=<agent>` takes the messages of a conversation, as `?intent=transcription` takes those of a
transcription ([0014](0014-live-transcription.md)). Clients for it exist. What is not built is refused with a code and
not passed over in silence.

### 4. Any speech-to-text works

A model that transcribes live is used live. For any other the gateway finds the pauses by loudness and sends each
phrase as a clip, so that Whisper on this computer and Groq can listen too. Loudness is simple and needs no
model. It takes a loud noise for speech.

### 5. Sentence by sentence

The answer is cut into sentences while the language model writes, and each is spoken at once. A person waits for the
first sentence and not for the whole answer.

### 6. An interruption is kept in the conversation

When the person speaks, the answer stops. The app says how much was heard, and the language model is told only that
part. Otherwise it would go on from words nobody heard.

### 7. The settings file only, for now

Agents are written in the file. The owner's instructions are not shown to apps, because they may hold what is not for
visitors.

## Consequences

- An answer starts later than from a model that takes speech itself: three services are asked in turn.
- The tokens and the cost of the language model are not counted.
- What people say goes to one more service, which the owner has to choose with that in mind.
- Tools, telephone calls, a greeting and changing agents on the web page are left for later.
