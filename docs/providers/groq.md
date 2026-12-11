# Groq

[Groq](https://groq.com) serves Whisper models for speech to text and Orpheus
models for text to speech. Its API uses the OpenAI audio format, so speakmux
reaches it through the [OpenAI-compatible adapter](openai_compatible.md). That
page describes what is sent and how errors are reported. This page covers what
is specific to Groq.

The base URL is `https://api.groq.com/openai/v1`.

Last live run: **2026-12-11**. A plain transcription was called on both
Whisper models; the other speech-to-text checks were called on
`whisper-large-v3` only. Text to speech has not been verified yet; see
[Text to speech](#text-to-speech).

## Get a key

1. Create an account at <https://console.groq.com>.
2. Create an API key on the [keys page](https://console.groq.com/keys).
3. Give the key to speakmux as the credential of the `groq` provider. It is
   sent as a bearer token.

Groq's documentation describes a free tier with rate limits.

## Models

Prices and limits were read from Groq's documentation on 2026-12-11. They
were not measured. Check Groq's pages for current values.

| Model | Kind | Price | Limit | Live call |
| --- | --- | --- | --- | --- |
| `whisper-large-v3` | Speech to text | $0.111 per hour of audio | 25 MB per upload on the free tier | Passed on 2026-12-11 |
| `whisper-large-v3-turbo` | Speech to text | $0.04 per hour of audio | 25 MB per upload on the free tier | Passed on 2026-12-11 |
| `canopylabs/orpheus-v1-english` | Text to speech | $22 per million characters | 200 characters per request | Not verified |
| `canopylabs/orpheus-arabic-saudi` | Text to speech | $40 per million characters | 200 characters per request | Not verified |

Groq's documentation says that a clip shorter than 10 seconds is billed as 10
seconds. It lists these upload formats: flac, mp3, mp4, mpeg, mpga, m4a, ogg,
wav and webm. The live run sent WAV only.

## Speech to text

These were checked against Groq on 2026-12-11 and are replayed from recorded
answers in the test suite. Each is `partial` until the end-to-end run through
the gateway has passed.

| Capability | What was checked | Models called |
| --- | --- | --- |
| Transcription | A short English clip comes back as text. | `whisper-large-v3`, `whisper-large-v3-turbo` |
| Language hint | A clip sent with the hint `en`, and a Hindi clip sent with the hint `hi`. The Hindi transcript comes back in Devanagari script. | `whisper-large-v3` |
| Prompt | A clip with a personal name and a city, sent with a prompt that spells them. The check is that the prompt is sent and text comes back, not that the spelling improves. | `whisper-large-v3` |
| Segment timings | A 12-second clip comes back with its duration and a segment with start and end times. | `whisper-large-v3` |
| Word timings | The same clip comes back with a start and end time for each word. | `whisper-large-v3` |

The recordings were all made with `whisper-large-v3`.

Not available yet:

- **Detected language.** Groq names the language only in its detailed
  (`verbose_json`) answer, and as a word such as `English`, not as a code. A
  plain transcription carries no language. speakmux does not report a detected
  language for Groq yet.
- **Confidence.** Groq returns no score for a transcript.
- **Clip limits.** speakmux does not check a clip against Groq's upload limit
  before sending it. Groq's documentation gives the limit in the table above.
  No clip over the limit has been sent, so how Groq answers one has not been
  observed.

## Text to speech

Text to speech is **not verified**. Groq requires an administrator of the
organisation to accept the terms of each Orpheus model in the console before
the model can be used. Until then it answers every speech request with status
400 and this message:

> The model `canopylabs/orpheus-v1-english` requires terms acceptance. Please
> have the org admin accept the terms at
> https://console.groq.com/playground?model=canopylabs%2Forpheus-v1-english

That answer was observed on 2026-12-11. It is not recorded and no test
replays it. The adapter reports any answer with status 400 as
`invalid_request`, with the provider's message; see the table on the
[adapter page](openai_compatible.md#errors). The account used for the live
run had not accepted the terms, so no speech request has succeeded, and every
text-to-speech capability is `planned`.

What Groq's documentation says, not yet confirmed by a call:

- One request takes at most 200 characters of text. speakmux does not split
  longer text yet.
- The Orpheus page says WAV is the only output format. Groq's API reference
  also lists other formats and a speaking speed. speakmux sends whatever the
  request asks for and Groq decides; nothing is refused by speakmux itself.
- The English model has the voices `autumn`, `diana`, `hannah`, `austin`,
  `daniel` and `troy`. The Arabic model has `abdullah`, `fahad`, `sultan`,
  `lulwa`, `noura` and `aisha`.

The voice list speakmux returns holds all twelve voices, whichever model is
asked about. Each voice is marked with its language, `en` or `ar`. Use an
English voice with the English model and an Arabic voice with the Arabic
model.

## Errors and rate limits

Groq's errors have the OpenAI shape, so the table on the
[adapter page](openai_compatible.md#errors) applies. Two were recorded from
Groq itself:

| Case | Groq answers | speakmux reports |
| --- | --- | --- |
| A key Groq does not know | 401, `Invalid API Key` | `provider_auth` |
| A model that does not exist | 404, `The model ... does not exist or you do not have access to it.` | `invalid_request` |

Groq's documentation says that a rate limit is answered with status 429 and
a `retry-after` header in seconds. speakmux reports such an answer as
`provider_quota` with the wait. The live tests do not provoke a rate limit,
so no such answer from Groq has been observed: the recording is built from
the documented answer and is marked as such.

On 2026-12-11 every recorded transcription answer for `whisper-large-v3`
carried these two headers:

| Header | Value |
| --- | --- |
| `x-ratelimit-limit-requests` | `2000` |
| `x-ratelimit-limit-audio-seconds` | `7200` |

The headers give the two numbers only. They do not say which period of time
each number covers, and speakmux has not measured it. Read Groq's
[rate limits page](https://console.groq.com/docs/rate-limits) for what Groq
documents about these headers and about the limits of each model. The console
shows the limits of your own organisation.

## The recordings

The recorded answers are in
`crates/speakmux-providers/src/groq/recordings/`. They are Groq's own answers,
with two exceptions that each recording's `note` states:

- Groq puts a request id in the `x_groq.id` field of every transcription
  answer. It is replaced with zeros before the answer is saved. Nothing else
  in the answer is changed. An answer that cannot be cleaned with certainty
  is not saved.
- The rate-limit answer is built from Groq's documentation, as said above.

No recording holds a key, an organisation id or an address. A test checks
this on every run.

The clips that were sent are in `testdata/audio/`.

## Run the live tests

The live tests need a key in the environment variable `GROQ_API_KEY`. They are
skipped by default and never run in CI.

```sh
cargo test -p speakmux-providers --lib groq::live -- --ignored --test-threads=1
```

One run makes nine requests to Groq. Set `SPEAKMUX_RECORD=1` to save the
answers as the recordings again; any other value saves nothing. Read every
changed file under `recordings/` before you commit it.

## Terms

Use of Groq is subject to the
[Groq Services Agreement](https://console.groq.com/docs/legal/services-agreement).
