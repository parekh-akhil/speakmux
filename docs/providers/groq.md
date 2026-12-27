# Groq

[Groq](https://groq.com) turns speech into text with OpenAI's Whisper models and text into speech with Orpheus, in
English and Arabic. It has a free tier with rate limits.

| | |
| --- | --- |
| Speech to text | `whisper-large-v3` and the cheaper `whisper-large-v3-turbo`, with word times and segments, for files up to 25 MB on the free tier |
| Live transcription | None |
| Text to speech | `canopylabs/orpheus-v1-english` and `canopylabs/orpheus-arabic-saudi`, six voices each, as WAV only |
| Cost | $0.04 or $0.111 an hour of audio, and $22 or $40 for a million characters of speech. See [Models](#models) |
| Good to know | [Accept the terms](#accept-the-model-terms-first) of the speech models in Groq's console first, or every speech request fails |

## Get a key

1. Create an account at <https://console.groq.com>.
2. Create an API key on the [keys page](https://console.groq.com/keys).
3. Give the key to speakmux as the credential of the `groq` provider. It is
   sent as a bearer token.
4. For text to speech, accept the terms of each Orpheus model in the console.
   See [Accept the model terms first](#accept-the-model-terms-first).

`speakmux provider add groq` does step 3 for you: it asks for the key, tests it at no cost and saves it. Or name
it in the settings file:

```toml
[providers.groq]
credentials = ["env:GROQ_API_KEY"]
```

Then try it. Both commands count against the limits of your key, or are paid:

```sh
speakmux say "Hello from speakmux." --out hello.wav --model groq/canopylabs/orpheus-v1-english --voice troy
speakmux transcribe hello.wav --model groq/whisper-large-v3-turbo
```

An app names the same models, or a route that has them. The base URL is `https://api.groq.com/openai/v1`.

## Models

Prices and limits were read from Groq's documentation on 2026-12-11. They
were not measured. Check Groq's pages for current values.

| Model | Kind | Price | Limit |
| --- | --- | --- | --- |
| `whisper-large-v3` | Speech to text | $0.111 per hour of audio | 25 MB per upload on the free tier |
| `whisper-large-v3-turbo` | Speech to text | $0.04 per hour of audio | 25 MB per upload on the free tier |
| `canopylabs/orpheus-v1-english` | Text to speech | $22 per million characters | 200 characters per request |
| `canopylabs/orpheus-arabic-saudi` | Text to speech | $40 per million characters | 200 characters per request |

Groq's documentation says that a clip shorter than 10 seconds is billed as 10
seconds. It lists these upload formats: flac, mp3, mp4, mpeg, mpga, m4a, ogg,
wav and webm. Both live runs sent WAV only.

## Speech to text

Both Whisper models take the same requests, through the [OpenAI-compatible adapter](openai_compatible.md):

| What an app may send | What it gets |
| --- | --- |
| A clip | Its text |
| `language` | A hint for Whisper, such as `hi`. Without one, Whisper finds the language itself |
| `prompt` | Names and terms to expect, passed on to Whisper |
| `response_format=verbose_json` | Segments with their times, and the length of the clip |
| `timestamp_granularities[]=word`, with `verbose_json` | The start and end of each word |

Not available yet:

- **Detected language.** Groq names the language only in its detailed
  (`verbose_json`) answer, and as a word such as `English`, not as a code. A
  plain transcription carries no language. speakmux passes that word on in a
  `verbose_json` answer, and does nothing else with it yet.
- **Confidence.** Groq returns no score for a transcript.
- **Clip limits.** The gateway refuses a clip over the upload limit in the
  table above with `input_too_large`, before anything is sent to Groq. The
  capability is still `planned`, because no conformance test covers it for
  Groq. No clip over the limit has been sent, so how Groq answers one has not
  been observed.

## Text to speech

### Accept the model terms first

Groq requires an administrator of the organisation to accept the terms of
each Orpheus model in the console before the model can be used. A new account
has not accepted them. Until it does, Groq answers every speech request with
status 400 and this message:

> The model `canopylabs/orpheus-v1-english` requires terms acceptance. Please
> have the org admin accept the terms at
> https://console.groq.com/playground?model=canopylabs%2Forpheus-v1-english

A client of the gateway gets status 400 with the code `invalid_request` and the
fixed message "the provider refused the request as invalid". It does not see
Groq's message. The log has that message only with
[`log_provider_messages = true`](../configuration.md#server) in `[server]`: if
speech requests end this way, turn it on, start the gateway again and repeat
the request to find the cause.

Groq's answer was observed on 2026-12-11, before the terms were accepted. It is
not recorded and no test replays it.

### Voices

The voice names are from Groq's documentation. Each model has six:

| Model | Voices | Language |
| --- | --- | --- |
| `canopylabs/orpheus-v1-english` | `autumn`, `diana`, `hannah`, `austin`, `daniel`, `troy` | `en` |
| `canopylabs/orpheus-arabic-saudi` | `abdullah`, `fahad`, `sultan`, `lulwa`, `noura`, `aisha` | `ar` |

The voice list speakmux returns is the list of the model you ask about. The
model name must match exactly. For any other model name the list is empty.

Groq rejects a voice of the other model. A request for the English model with
the voice `fahad` was answered with status 400 and this message:

> voice must be one of the following voices: [autumn diana hannah austin
> daniel troy]

The adapter does not check the voice: it sends the request, and reports Groq's
answer as `invalid_request`. The gateway checks it first. It refuses a voice
that is not in the list of the model with `unsupported_capability`, sends
nothing to Groq, and a chain moves on to its next target.

### Output format

WAV is the only output format. Groq's documentation says so, and on
2026-12-11 Groq answered a request for MP3, for Opus and for PCM, each with
status 400 and this message:

> response_format must be one of [wav]

The adapter therefore refuses a request for any format other than WAV with
`unsupported_capability`, and sends nothing to Groq. The gateway refuses it
before that, with `unsupported_format`. FLAC, Ogg, WebM and MPEG-4 audio were
not sent to Groq; they are refused because of that message and the
documentation.

The WAV files that came back from Groq on 2026-12-11 all had the same format:

- 16-bit PCM, one channel, 24000 samples per second.
- The two length fields of the file hold `0xFFFFFFFF`, which means that the
  length is not known. The samples run to the end of the file. Some audio
  tools do not accept such a file as it is.
- A `LIST` chunk before the samples names the encoder (`Lavf61.7.100`).

### Speaking speed

Not supported. A request that sets a speed other than 1.0 fails with the
error code `unsupported_capability`, and nothing is sent to Groq.

Groq does not reject a speed: it accepted one and ignored it. On 2026-12-11
a request to `canopylabs/orpheus-v1-english` with a speed of 1.25, and one
with a speed of 2.0, each came back with status 200. In each case the speech
took as long as the same sentence without a speed. This was checked once by
hand. No test repeats the call to Groq, and the Arabic model was not checked.
Groq's Orpheus page lists no speed parameter. Its API reference lists one,
from 0.5 to 5.

speakmux refuses the request, for either model, so that you do not get speech
at a pace you did not ask for, and so that a fallback chain can move on to a
provider that changes the speed.

A speed of exactly 1.0 is not refused. It asks for the normal pace, so
speakmux sends the request without the `speed` field. A request that sets no
speed is sent as before.

### Long text

Groq's documentation says that one request takes at most 200 characters of
text. The gateway splits longer text into pieces within that limit and joins
their audio into one WAV file; `[chunking]` in the
[configuration](../configuration.md#chunking) holds its settings. With
chunking off it refuses such text with `input_too_large`.

On 2026-12-15 a text of 240 characters was sent end to end to the English
model. It was spoken in two pieces and came back as one file of 16.4 seconds.
On 2026-12-16 the audio of such a text was transcribed back and matched the
text word for word. That is one run with one short text. The capability is
still `planned`, because it has no conformance test and no recording for Groq.

The adapter alone does not split text or check its length. Groq did not reject
a longer request on 2026-12-11. A request with 240 characters was sent three
times to the English model. Twice it came back with status 200 and about 19
seconds of audio. Once no answer arrived within 60 seconds. Whether the audio held all of the text was not established.

## Errors and rate limits

Groq's errors have the OpenAI shape, so the table on the
[adapter page](openai_compatible.md#errors) applies. Two were recorded from
Groq itself:

| Case | Groq answers | speakmux reports |
| --- | --- | --- |
| A key Groq does not know | 401, `Invalid API Key` | `provider_auth` |
| A model that does not exist | 404, `The model ... does not exist or you do not have access to it.` | `invalid_request` |

The end-to-end run of 2026-12-15 repeated the first case. A chain whose first
target had a rejected key, for `whisper-large-v3`, was answered by its second
target. A request that named `whisper-large-v3-turbo` with the rejected key
directly got status 502 with the code `provider_auth`.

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

Both recorded speech answers for `canopylabs/orpheus-v1-english` carried
these two:

| Header | Value |
| --- | --- |
| `x-ratelimit-limit-requests` | `100` |
| `x-ratelimit-limit-tokens` | `1200` |

The headers give the numbers only. They do not say which period of time each
number covers, and speakmux has not measured it. Read Groq's
[rate limits page](https://console.groq.com/docs/rate-limits) for what Groq
documents about these headers and about the limits of each model. The console
shows the limits of your own organisation.

## How it was tested

Groq's API uses the OpenAI audio format, so speakmux reaches it through the
[OpenAI-compatible adapter](openai_compatible.md), whose page describes what is sent and how errors are reported.
There were two live runs:

- **2026-12-11**, through the adapter. Its answers are recorded and replayed in the test suite. The recorded
  speech answers are from `canopylabs/orpheus-v1-english`.
- **2026-12-15**, end to end: the OpenAI Python SDK called a running gateway. The script is in
  [scripts/e2e](../../scripts/e2e/README.md), and all of its checks passed. All four models answered.

In both runs a plain transcription was called on both Whisper models, and the other speech-to-text checks on
`whisper-large-v3` only. Speech was synthesized on both Orpheus models. Each capability below passed in
both runs and is `done` in [PROVIDERS.md](../../PROVIDERS.md).

### Speech to text, as checked

| Capability | What was checked | Models called |
| --- | --- | --- |
| Transcription | A short English clip comes back as text. | `whisper-large-v3`, `whisper-large-v3-turbo` |
| Language hint | A clip sent with the hint `en` (through the adapter only), and a Hindi clip sent with the hint `hi`. The Hindi transcript comes back in Devanagari script. | `whisper-large-v3` |
| Prompt | A clip with a personal name and a city, sent with a prompt that spells them. The check is that the prompt is sent and text comes back, not that the spelling improves. | `whisper-large-v3` |
| Segment timings | A 12-second clip comes back with its duration and a segment with start and end times. | `whisper-large-v3` |
| Word timings | The same clip comes back with a start and end time for each word. | `whisper-large-v3` |

The recordings were all made with `whisper-large-v3`.

### Text to speech, as checked

| Capability | What was checked | Models called |
| --- | --- | --- |
| Synthesis | A short sentence comes back as audio. The English answer is recorded. | `canopylabs/orpheus-v1-english`, `canopylabs/orpheus-arabic-saudi` |
| WAV output | The audio is a WAV file. The answer of the English model is recorded. | `canopylabs/orpheus-v1-english`, `canopylabs/orpheus-arabic-saudi` |
| Voices | Each model has its own voice list, fixed in code; there is no recorded answer. Two voices of the English model and one of the Arabic model produced speech in the live tests, and Groq rejected an Arabic voice for the English model. One voice of each model was called end to end. | `canopylabs/orpheus-v1-english`, `canopylabs/orpheus-arabic-saudi` |

The live tests, last run on 2026-12-11, synthesize with three voices: `troy`
and `autumn` on the English model, and `abdullah` on the Arabic model. The
end-to-end run of 2026-12-15 called `troy` and `abdullah`. On 2026-12-11
`fahad` was also synthesized once by hand on the Arabic model; no test repeats
that call. The other eight voices were not called.

### The recordings

The recorded answers are in
`crates/speakmux-providers/src/groq/recordings/`. They are Groq's own answers,
with two exceptions that each recording's `note` states:

- Groq puts a request id in the `x_groq.id` field of every transcription
  answer. It is replaced with zeros before the answer is saved. Nothing else
  in the answer is changed. An answer that cannot be cleaned with certainty
  is not saved.
- The rate-limit answer is built from Groq's documentation, as said above.

The two speech recordings, `tts_synthesis` and `tts_format_wav`, are WAV
files, saved as Groq sent them. Each is about 96 kB and holds two seconds of
audio: the sentence "This is a test." spoken by the voice `troy`.

No recording holds a key, an organisation id or an address. A test checks
this on every run. Of a WAV file it reads every chunk except the format and
the samples: samples are not text, and any bytes can occur in them by chance.
A WAV file is not saved when its format chunk is longer than 40 bytes, or
when its samples are said to be longer than the file. A sample length of
`0xFFFFFFFF` is the one exception, because Groq writes it for "not known".

The clips that were sent for speech to text are in `testdata/audio/`.

## Run the live tests

The live tests need a key in the environment variable `GROQ_API_KEY`. They are
skipped by default and never run in CI.

```sh
cargo test -p speakmux-providers --lib groq::live -- --ignored --test-threads=1
```

One run makes fourteen requests to Groq: nine for speech to text and errors,
and five for text to speech. To run the text-to-speech tests alone, use
`groq::live::live_tts` in place of `groq::live`.

Set `SPEAKMUX_RECORD=1` to save the answers as the recordings again; any other
value saves nothing. Read every changed file under `recordings/` before you
commit it.

The end-to-end run has its own script and its own page:
[scripts/e2e](../../scripts/e2e/README.md).

## Terms

Use of Groq is subject to the
[Groq Services Agreement](https://console.groq.com/docs/legal/services-agreement).
