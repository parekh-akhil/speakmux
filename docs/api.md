# API

speakmux answers the audio requests of the OpenAI API: speech to text and text to speech. Code
written for OpenAI works with it after two changes: the base URL and the key. This page lists every
endpoint, what it takes and what it answers, and where it differs from OpenAI.

The base URL is the address of `listen` with `/v1`, by default `http://127.0.0.1:8080/v1`.
[configuration.md](configuration.md#server) says how to change the address. The server speaks
HTTP/1.1, without TLS.

| Endpoint | What it does |
| --- | --- |
| [`POST /v1/audio/transcriptions`](#post-v1audiotranscriptions) | Speech to text |
| [`POST /v1/audio/speech`](#post-v1audiospeech) | Text to speech |
| [`GET /v1/realtime`](#get-v1realtime) | Live transcription, over a WebSocket |
| [`GET /v1/models`](#get-v1models) | The models a request may name |
| [`GET /v1/audio/voices`](#get-v1audiovoices) | The voices of a text-to-speech model |
| [`/passthrough/{provider}/...`](#passthroughprovider) | A provider's own API, with a gateway key in place of the provider's |
| [`GET /health`](#get-health) | Whether the server runs |
| [`GET /metrics`](#get-metrics) | Numbers for the owner's own monitoring, while that is on |

The shell examples on this page are for a POSIX shell, such as `bash`. They run in the root of a
checkout of the repository, and expect a gateway with the configuration of the
[terminal example](../README.md#without-the-setup) and its key in `SPEAKMUX_GATEWAY_KEY`.

## Authentication

Send a gateway key with every request:

```text
Authorization: Bearer <key>
```

The gateway's keys are set in [`[server.auth]`](configuration.md#serverauth), or made one per app
on the web page under Access keys. They are not the keys of your providers: a client never needs
one of those.

A request without a valid key gets 401 with the code `invalid_api_key`, also when its path does not
exist. `GET /health` needs no key. No request needs one while `[server.auth]` has `enabled = false`,
which is allowed only on a loopback address. The OpenAI SDKs need some key to be set even then; any
text will do.

## Naming a model

The `model` of a request is one of:

- **The name of a chain** of the configuration, such as `default-stt`. The gateway tries the targets
  of the chain in order. See [routing.md](routing.md).
- **`provider/model`**, where `provider` is the name of a provider entry of the configuration, such as
  `groq/whisper-large-v3-turbo`. The gateway tries that model with each key of the entry.

`GET /v1/models` lists them all. OpenAI's own names, such as `whisper-1` or `tts-1`, are not known
unless a chain has that name. Any other name gets 404 `model_not_found`, and so does a
`provider/model` that serves only the other direction. A chain of the other kind, a text-to-speech
chain in a transcription request for example, gets 400 `chain_kind_mismatch`. No provider is called in
any of these cases.

## `POST /v1/audio/transcriptions`

Turns a clip into text. The body is `multipart/form-data`.

| Field | Required | Default | What it is |
| --- | --- | --- | --- |
| `file` | Yes | | The clip, once and not empty |
| `model` | Yes | | A speech-to-text chain or `provider/model` |
| `language` | No | Not sent | The language of the clip, such as `en`. Passed to the provider. It also chooses the chain: when the chain you name has another for this language in its [`languages`](configuration.md#a-chain-for-each-language-chainsnamelanguages), that one runs the request. A target whose model lists its languages and not this one is refused with `unsupported_language` |
| `prompt` | No | Not sent | Text that guides the transcription. Passed to the provider |
| `response_format` | No | `json` | `json`, `text` or `verbose_json` |
| `timestamp_granularities[]` | No | `segment`, with `verbose_json` | `word`, `segment` or both, each as a field of its own. Only with `verbose_json` |
| `stream` | No | `false` | `true` for the text [as it is found](#the-text-as-it-is-found). Not with `verbose_json` |
| `temperature` | No | | Accepted and ignored. It is not passed on |

- The audio format is read from the file name's extension, in upper or lower case: `wav`, `mp3`,
  `mpeg`, `mpga`, `m4a`, `mp4`, `flac`, `ogg`, `opus`, `webm` or `pcm`. When the extension is none of
  these, the content type of the part is used, such as `audio/wav` or `audio/x-m4a`. When that does
  not help either, the answer is 400 `unsupported_format`.
- A model may take fewer formats than the gateway knows. The gateway does not convert a clip: a
  target that does not take its format refuses it. Deepgram, Gemini, Gnani and Sarvam refuse raw `pcm`, which
  has no header to give its rate.
- Providers differ in what they do with the fields. Deepgram, Sarvam and Gnani's `prisma-v3.0` find the
  language themselves when none is sent. Deepgram, Gemini, Gnani and Sarvam's `saaras:v4` take no free-text `prompt`: each splits it at commas and line ends into
  words to expect, such as names. Gemini gives word timings but no segments, and does not take a
  `prompt` together with word timings. A target that cannot do what the request asks refuses it with
  `unsupported_capability` before it is called, and the chain moves on. So Gemini refuses a request
  for segments, alone or together with words, Gnani refuses `verbose_json` and clips over 30
  seconds, Sarvam refuses words together with segments, and OpenAI's `gpt-transcribe` refuses `verbose_json`. A model on this computer refuses `verbose_json` and a `prompt`; [KNOWN_ISSUES.md](../KNOWN_ISSUES.md) says what a fix would need. Key terms are not counted: a prompt over the provider's limit goes to it, and its
  refusal, a 400, is `invalid_request`, which does not fall back. The pages of
  [Deepgram](providers/deepgram.md#speech-to-text), [Gemini](providers/gemini.md#speech-to-text),
  [Gnani](providers/gnani.md#speech-to-text), [Groq](providers/groq.md#speech-to-text),
  [OpenAI](providers/openai.md#speech-to-text), [Sarvam](providers/sarvam.md#speech-to-text) and
  [this computer](providers/local.md#what-a-request-may-ask) have the details.
- `srt`, `vtt` and any other `response_format` get 400 `invalid_request`.
- An empty `language` or `prompt` counts as not sent. A field that this table does not name is
  ignored. A field written twice gets 400, except `timestamp_granularities[]`, which may be repeated,
  and `temperature`, which is not read.

With `curl`:

```sh
curl http://127.0.0.1:8080/v1/audio/transcriptions \
  -H "Authorization: Bearer $SPEAKMUX_GATEWAY_KEY" \
  -F file=@testdata/audio/en-weather.wav \
  -F model=groq/whisper-large-v3-turbo
```

With the [OpenAI Python SDK](https://github.com/openai/openai-python):

```python
import os

from openai import OpenAI

client = OpenAI(
    base_url="http://127.0.0.1:8080/v1",
    api_key=os.environ["SPEAKMUX_GATEWAY_KEY"],
    max_retries=0,
)

with open("testdata/audio/en-weather.wav", "rb") as audio:
    transcript = client.audio.transcriptions.create(
        model="groq/whisper-large-v3-turbo",
        file=audio,
    )
print(transcript.text)
```

[Retries](#retries) says why the example sets `max_retries`.

### The answer

`json` gives the text in an object:

```json
{"text": " What is the weather in Mumbai today?"}
```

`text` gives the text alone, as `text/plain; charset=utf-8`.

`verbose_json` gives the text with its language, its length in seconds and its timings. This answer is
shortened:

```json
{
  "task": "transcribe",
  "language": "english",
  "duration": 12.629312512,
  "text": " speech recognition turns spoken word into text ...",
  "segments": [
    {
      "id": 0,
      "seek": 0,
      "start": 0.0,
      "end": 12.62,
      "text": " speech recognition turns spoken word into text ...",
      "tokens": [50365, 6218, 11150],
      "temperature": 0.0,
      "avg_logprob": -0.102424376,
      "compression_ratio": 1.3839285,
      "no_speech_prob": 0.000021636486
    }
  ],
  "words": [{"word": "speech", "start": 0.48, "end": 1.28}]
}
```

- `segments` is there when `segment` was asked for, or when no granularity was. `words` is there when
  `word` was asked for.
- A value that the provider did not give is `null`. That can be `language`, `duration`, and of a
  segment `seek`, `tokens`, `temperature`, `avg_logprob`, `compression_ratio` and `no_speech_prob`.
  The gateway never makes up a value. Check for `null` before you use one of them.
- `language` is what the provider wrote. A full name is put in lower case, as OpenAI writes it:
  `English` becomes `english`. A code, such as `en` or `pt-BR`, is passed on as it is. So two providers
  can name one language in two ways.

### The text as it is found

With `stream=true` the answer is `text/event-stream`, in the shape of the OpenAI API. Each event is a line
`data: ` with a JSON object:

```text
data: {"type":"transcript.text.delta","delta":"What is the weather"}

data: {"type":"transcript.text.delta","delta":" in Mumbai today?"}

data: {"type":"transcript.text.done","text":"What is the weather in Mumbai today?"}
```

- **`transcript.text.done`** has all of the text, the one to keep, and `usage` when the provider counts
  tokens.
- **What streams.** `X-Speakmux-Streamed` is `provider` when the provider sends the text while it finds
  it, as OpenAI's `gpt-transcribe` does, and `pieces` when it answers only at the end. The whole text is
  then one `delta`, so an app that asks for events gets events from every provider, but no sooner.
- **Fallback** works until the first words. From then on the answer stays with its provider. One that fails
  part-way, or sends nothing for `idle_timeout_ms`, ends the events with one of type `error`, whose `error`
  is the object of [every other error](#errors). No `transcript.text.done` follows it.
- With `[streaming]` off, `stream=true` gets 400 `invalid_request`.

The clip must be finished before it is sent. For words while someone speaks there is
[`GET /v1/realtime`](#get-v1realtime).

## `POST /v1/audio/speech`

Turns text into speech. The body is a JSON object, sent as `application/json`.

| Field | Required | Default | What it is |
| --- | --- | --- | --- |
| `model` | Yes | | A text-to-speech chain or `provider/model` |
| `input` | Yes | | The text to speak. Not only whitespace |
| `voice` | Unless the chain has a default voice | `default_voice` of the chain | A voice of the provider or the name of a [voice alias](configuration.md#voices), as a string, or as an object `{"id": "<voice>"}` |
| `response_format` | No | `default_speech_format` of `[server]`, which is `wav` unless the configuration changes it | A format of the table below |
| `speed` | No | Not sent | A number from 0.25 to 4.0. Passed to the provider |
| `instructions` | No | Not sent | How to speak the text. Passed to a target that takes instructions. Another target speaks without them, and the answer says so in `X-Speakmux-Ignored` |
| `language` | No | Found from the script of `input`, else `default_language` of the chain | The language of the text. A field of speakmux, not of OpenAI. It also chooses the voice of an alias, and the chain: when the chain you name has another for this language in its [`languages`](configuration.md#a-chain-for-each-language-chainsnamelanguages), that one runs the request. A target whose model lists its languages and not this one is refused with `unsupported_language`, and the chain moves on; a model with no list is called (`enforce` of `[language]` turns the check off). It is handed to the provider's adapter. No adapter today has a place for it in its requests, so none sends it, and the answer says so in `X-Speakmux-Ignored` when you sent one |
| `stream_format` | No | Not sent: the whole audio | `audio` or `sse`: the speech [as it is made](#streamed-speech) |

- The voice is the provider's own name, not OpenAI's: `alloy` works only where the provider has an
  `alloy`, or where the configuration has a voice alias of that name. An alias stands for a voice of
  each target, and of each language where the configuration says so.
- Deepgram names a voice inside its model, as `aura-2-thalia-en`. Here the model is `aura-2` and the
  voice is `thalia-en`: the gateway joins them for Deepgram. A voice of Gemini is a name such as
  `Kore`.

- Without `voice` the voice is the `default_voice` of the chain that runs the request, else that of the
  chain you named. When neither has one, and for a `provider/model`, the answer is 400
  `invalid_request` with `param` `voice`. An error of any other field, or of `model`, comes before this
  one. An empty or blank `voice` is always an error.
- Without `language` the gateway looks at the letters of the text. By default it finds the 22
  languages that a script of their own gives away, such as Hindi, Japanese, Korean, Greek and Thai. When it finds none, the language is the `default_language` of the chain
  you named, if it has one. A language the gateway found or took from the chain counts like one you
  send. [configuration.md](configuration.md#voices-and-languages) has the settings. The answer says
  which language was used in `X-Speakmux-Language`.
- `GET /v1/audio/voices` lists the voices. A target that lists its voices and does not have the one you
  name, or that your alias has no voice for, refuses the request with `unsupported_capability`. When
  that ends the request, `param` is `voice`, and when you sent no `voice` the message says that the
  `default_voice` of the chain was refused, without naming it.
- When the language of the request chooses another chain of the [`languages`](configuration.md#a-chain-for-each-language-chainsnamelanguages)
  of the chain you name, the voices are those of that chain's targets: ask `GET /v1/audio/voices` with
  its name to see them. The `data` of the chain you name lists its own targets only.
- A `null` counts as not sent, and so does an empty `instructions` or `language`. A field that this
  table does not name is ignored.
- A model may have fewer formats than the gateway knows. Groq gives only `wav`. Gemini gives `wav`
  and `pcm`, Gnani also `mp3` and `opus`, and Deepgram and Sarvam also `flac`. A target that does not have the format
  refuses the request with `unsupported_format` or `unsupported_capability`.
- A `speed` is passed only to a target that has one: Deepgram takes 0.7 to 1.5, Gnani 0.8 to 1.2
  (0.85 to 1.15 on `timbre-v2.5`), Sarvam 0.5 to 2.0, a model on this computer 0.7 to 2.0, Groq and Gemini none.
  A target refuses a speed it does not have, other than 1.0, with `unsupported_capability`, and
  nothing is sent. The pages of [Deepgram](providers/deepgram.md#output-format),
  [Gemini](providers/gemini.md#output-format), [Gnani](providers/gnani.md#output-format) and
  [Sarvam](providers/sarvam.md#output-format) say
  which `pcm` rates each one gives.
- OpenAI's default format is MP3. The default here is WAV, because many providers have no MP3. Name
  the format when your code depends on it.
- Text longer than a target takes is spoken in pieces, and the pieces are joined, for `wav` and `pcm`.
  In another format such text gets 413 `input_too_large`. `[chunking]` in
  [configuration.md](configuration.md#chunking) has the switch and the limit.

| `response_format` | `Content-Type` of the answer |
| --- | --- |
| `wav` | `audio/wav` |
| `mp3` | `audio/mpeg` |
| `flac` | `audio/flac` |
| `ogg` | `audio/ogg` |
| `opus` | `audio/opus` |
| `webm` | `audio/webm` |
| `m4a` | `audio/mp4` |
| `pcm` | `audio/pcm`: 16-bit samples, one channel, 24000 a second, without a header |

With `curl`, saving the speech in `speech.wav`:

```sh
curl http://127.0.0.1:8080/v1/audio/speech \
  -H "Authorization: Bearer $SPEAKMUX_GATEWAY_KEY" \
  -H "Content-Type: application/json" \
  -d '{"model": "groq/canopylabs/orpheus-v1-english", "voice": "troy", "input": "This is a test."}' \
  --fail-with-body -o speech.wav
```

With `--fail-with-body`, `curl` ends with exit code 22 when the answer is an error. The file then holds
the error as JSON and no audio.

With the OpenAI Python SDK, with the `client` of the example above:

```python
speech = client.audio.speech.create(
    model="groq/canopylabs/orpheus-v1-english",
    voice="troy",
    input="This is a test.",
)
speech.write_to_file("speech.wav")
```

A chain with a `default_voice` needs no `voice`. With a chain `speak` whose `default_voice` is an
alias, and whose [`languages`](configuration.md#a-chain-for-each-language-chainsnamelanguages) hand
Arabic to another chain, the same request speaks English text and Arabic text, each with the alias's
voice for the model that speaks it:

```sh
curl http://127.0.0.1:8080/v1/audio/speech \
  -H "Authorization: Bearer $SPEAKMUX_GATEWAY_KEY" \
  -H "Content-Type: application/json" \
  -d '{"model": "speak", "input": "This is a test."}' \
  --fail-with-body -o speech.wav
```

The OpenAI Python SDK requires `voice` as an argument and has no `language` field for speech.
`openai.omit` leaves `voice` out of the body, and `extra_body` adds `language` to it:

```python
import openai

speech = client.audio.speech.create(
    model="speak",
    voice=openai.omit,
    input="This is a test.",
    extra_body={"language": "en"},
)
speech.write_to_file("speech.wav")
```

`voice=None` works too: the SDK sends `null`, which counts as not sent.

The answer is the audio itself. It is sent when all of it is there, not while the provider speaks.
Audio that came from one call is passed on as the provider sent it. The WAV files of Groq do not say
their length, and [some tools do not read such a file](providers/groq.md#output-format).

### Streamed speech

With `stream_format` the answer starts at the first sound and goes on while the speech is made.

| `stream_format` | The answer |
| --- | --- |
| `audio` | The audio itself, with the `Content-Type` of its format and no `Content-Length` |
| `sse` | Server-sent events, as `text/event-stream`, in the shape of the OpenAI API |

The events are lines `data: ` with a JSON object, and an empty line after each:

```text
data: {"type":"speech.audio.delta","audio":"UklGRv////9XQVZF..."}

data: {"type":"speech.audio.done","usage":{"input_tokens":7,"output_tokens":50,"total_tokens":57}}
```

- `audio` is a part of the file in base64. The parts, decoded and put one after the other, are the
  file. `usage` is `null` when the provider counts no tokens.
- **What streams.** `X-Speakmux-Streamed` says how the audio comes. `provider`: the provider sends it
  while it makes it. `pieces`: the provider gives finished audio, so a short text comes at once when it
  is ready, and a text over the target's limit comes one piece after the other. Deepgram gives `provider`
  in every format, Gemini in both of its formats, Gnani in all but Opus, and Sarvam in all but `pcm` over 24000 Hz. The rest give `pieces`.
  [PROVIDERS.md](../PROVIDERS.md) has the state of `stream` for each.
- **Fallback** works until the first sound. After it the answer stays with its provider, since another
  would start the text again in another voice.
- **When the provider fails part-way**, the speech ends there. As `audio`, the connection closes without
  the end of the body, and your HTTP library reports an incomplete answer. As `sse`, the last event is
  `{"type":"error","error":{...}}` with the error object of [every other error](#errors). The OpenAI
  SDK raises it as an error.
- **WAV** has `0xFFFFFFFF` in place of its two lengths, because they are not known at the start. Players
  play to the end. A program that reads the lengths must take the end of the answer instead.
- A text over the target's limit can be streamed as `wav` or `pcm`, as without streaming.
- An error before the first sound is an ordinary error answer.

`[streaming]` in [configuration.md](configuration.md#streaming) has the switch and the longest silence.
While it is off, `audio` gets the whole audio as one answer, and `sse` gets 400.

With the OpenAI Python SDK, playing or saving the audio as it comes:

```python
with client.audio.speech.with_streaming_response.create(
    model="speak",
    voice="narrator",
    input="A long text, spoken from its first sentence on.",
    response_format="pcm",
    stream_format="audio",
) as speech:
    for piece in speech.iter_bytes():
        ...
```

## `GET /v1/realtime`

Live transcription, and [conversations with a voice agent](#a-conversation-with-a-voice-agent) with `?model=`
in place of `intent`. `GET /v1/realtime?intent=transcription` is a WebSocket: an app sends audio while someone speaks and gets
the words back as they are said. The messages are those of a transcription session of OpenAI's Realtime
API. `[streaming]` in
[configuration.md](configuration.md#streaming) has the switch and the limits.

The key goes in `Authorization`, as for any request. A browser cannot send that header with a WebSocket,
and a page of another site is refused with 403 `forbidden_origin`, so an app on a web page needs a server
of its own in between. An error before the socket opens is an ordinary error answer.

Every message is the text of one JSON object with a `type`. The first one sets the session up:

```json
{
  "type": "session.update",
  "session": {
    "type": "transcription",
    "audio": {
      "input": {
        "format": { "type": "audio/pcm", "rate": 16000 },
        "transcription": { "model": "deepgram/nova-3", "language": "en" },
        "turn_detection": { "type": "server_vad", "silence_duration_ms": 500 }
      }
    }
  }
}
```

| Field of `session.audio.input` | Default | What it takes |
| --- | --- | --- |
| `transcription.model` | Required | A chain or a `provider/model`, as in any transcription |
| `transcription.language` | None | A language code. `languages` with one entry means the same. Name it when you know it: a live session of Deepgram without one uses its model for ten languages, which costs more and has no Gujarati, and `prisma-v2.5` of Gnani needs one |
| `transcription.prompt`, `transcription.keywords` | None | Words to expect; the list is added to the prompt, with commas |
| `format.rate` | `24000` | `8000`, `16000`, `24000` or `48000`. The audio is `audio/pcm`: mono, signed 16 bits, little-endian |
| `turn_detection` | `server_vad` with 500 ms | `server_vad` ends a phrase after `silence_duration_ms` of silence, from 1 to 10000. An explicit `null` leaves that to the app. OpenAI's `gpt-live-transcribe` finds no silences: it refuses `server_vad`, and without the field `session.updated` says `null` |

A field that is not in the table is skipped. The settings of an open session cannot be changed.

What an app sends after that:

| `type` | What it does |
| --- | --- |
| `input_audio_buffer.append` | Sends `audio`, base64 of whole samples. A message may have 1 MiB; pieces of 20 to 250 milliseconds give the earliest words |
| `input_audio_buffer.commit` | Ends the phrase now |

What the gateway sends:

| `type` | When, and what it holds |
| --- | --- |
| `session.created` | At once |
| `session.updated` | A provider has opened its session, or another one goes on with it. `speakmux` has the `provider`, `model`, `attempts` and `language`, as the headers of another answer do |
| `input_audio_buffer.speech_started` | Someone began to speak, at `audio_start_ms`, from a provider that says so |
| `speakmux.transcript.partial` | `transcript`: all words of the phrase so far, of which some may still change. Each replaces the one before. This event is not OpenAI's. Gnani gives a phrase whole, so it has none |
| `conversation.item.input_audio_transcription.delta` | `delta`: words that are settled. Put after each other they are the text of the phrase, unless another session went on with it: `completed` always has the right text |
| `input_audio_buffer.committed` | The phrase was ended, by the app or by a silence |
| `conversation.item.input_audio_transcription.completed` | `transcript`: the whole phrase. `speakmux` has its `start` and `end` in seconds, its `language`, and its `words` with their times, where the provider gives them |
| `error` | `error` is the object of [every other error](#errors), with the `event_id` of the message at fault |

The events of one phrase share an `item_id`. An error about a message leaves the session open.

- **Fallback** works until a provider has opened its session. Audio sent meanwhile is held, up to five
  seconds of it. A target without live sessions is passed over. Live sessions are built for `nova-3` of Deepgram, `gemini-transcribe-live-1` of Gemini,
  and `prisma-v3.0` and `prisma-v2.5` of Gnani, whose live tests passed on 2026-12-24, and for
  `gpt-live-transcribe` of OpenAI, which has not been tried with OpenAI itself yet;
  `stt.live` in [PROVIDERS.md](../PROVIDERS.md) has their status.
- **One session over several.** When the provider's session breaks, or gets close to the longest the
  provider allows, the gateway opens another one, with the same target or the next that can, and sends it
  the audio whose words are not complete. The app does nothing: the `item_id`s and the times go on, and
  `session.updated` comes again when another target took over. The details are in
  [routing.md](routing.md#live-transcription).
- **A silent provider.** When someone has been speaking and the provider answers nothing for
  `idle_timeout_ms`, its session counts as broken.
- **The end.** Close the socket when the speaker is done; to get the last words first, send
  `input_audio_buffer.commit` and wait for `completed`. At `max_session_seconds`, or after
  `client_idle_seconds` without audio, the gateway sends the last words, an `error` with the code
  `session_expired`, and closes with 1000. It closes with 1001 when it stops, and with 1011 after an
  `error` when no target could open a session, or go on with one that broke.
- **Many at once.** At most `max_sessions` are open; one more gets 429 `too_many_sessions`.
- `input_audio_buffer.clear` is refused, because the audio has already been passed on.

With the Python package `websockets`, sending a WAV file of 16-bit mono audio at the speed of speech:

```python
import base64, json, os, threading, time, wave
from websockets.sync.client import connect

headers = {"Authorization": f"Bearer {os.environ['SPEAKMUX_GATEWAY_KEY']}"}
with (
    wave.open("testdata/audio/en-weather.wav") as clip,
    connect(
        "ws://127.0.0.1:8080/v1/realtime?intent=transcription",
        additional_headers=headers,
    ) as socket,
):
    rate = clip.getframerate()
    socket.send(json.dumps({"type": "session.update", "session": {
        "type": "transcription",
        "audio": {"input": {
            "format": {"type": "audio/pcm", "rate": rate},
            "transcription": {"model": "deepgram/nova-3", "language": "en"},
            "turn_detection": None,
        }},
    }}))

    def speak():
        while audio := clip.readframes(rate // 10):
            sent = base64.b64encode(audio).decode()
            socket.send(json.dumps({"type": "input_audio_buffer.append", "audio": sent}))
            time.sleep(0.1)
        socket.send(json.dumps({"type": "input_audio_buffer.commit"}))

    threading.Thread(target=speak).start()
    for message in socket:
        event = json.loads(message)
        if event["type"] == "speakmux.transcript.partial":
            print("...", event["transcript"])
        elif event["type"].endswith("transcription.completed"):
            print(event["transcript"])
            break
        elif event["type"] == "error":
            raise SystemExit(event["error"]["message"])
```

### A conversation with a voice agent

`GET /v1/realtime?model=<agent>` is a WebSocket for a spoken conversation: an app sends what the person says and
gets the agent's voice back, with the words of both. `<agent>` is the name of an
[`[agents.<name>]`](configuration.md#voice-agents-agentsname) of the settings file. Another name gets 404 `model_not_found`. The
messages are those of a conversation of OpenAI's Realtime API, so its clients work when they can be given another
address. The key, the limits of `[streaming]` and the end of a session are as for a live transcription.

A session can start without settings. `session.update` changes them:

| Field of `session` | Default | What it takes |
| --- | --- | --- |
| `instructions` | Those of the agent | What the language model is told, up to 16000 characters, in place of what the settings file says. The file's own are never sent to an app |
| `audio.input.format.rate` | `24000` | `8000`, `16000`, `24000` or `48000`, as `audio/pcm`: mono, signed 16 bits, little-endian |
| `audio.input.transcription.language` | The agent's `language` | A language code, or `null` |
| `audio.input.turn_detection` | `server_vad` with 500 ms | `silence_duration_ms` ends a phrase. With `create_response` `false`, the end of a phrase starts no answer. With `interrupt_response` `false`, speaking does not stop one. `null` leaves both to the app (push to talk) |
| `audio.output.voice` | The agent's `voice` | A voice of the model that speaks, or a name of `[voices.aliases]` |

The settings under `audio.input` are fixed once audio was sent; the others can change at any time. Tools, text without
speech and another output format are refused. The answer is always `audio/pcm` at 24000.

What an app sends:

| `type` | What it does |
| --- | --- |
| `input_audio_buffer.append` | Sends `audio`, base64 of whole samples. Send silence too, or a pause cannot be found |
| `input_audio_buffer.commit` | Ends the phrase now |
| `response.create` | Asks for an answer now, with `response.instructions` for this one alone if it has them |
| `response.cancel` | Stops the answer |
| `conversation.item.create` | Adds a `message` of `user` or `assistant` as text, without an answer |
| `conversation.item.truncate` | Says that the person heard the answer `item_id` only up to `audio_end_ms` |

What the gateway sends, besides `session.created`, `session.updated` and `error`:

| `type` | When, and what it holds |
| --- | --- |
| `input_audio_buffer.speech_started`, `speech_stopped` | The person began to speak, or paused |
| `input_audio_buffer.committed` | A phrase is over and is part of the conversation |
| `conversation.item.input_audio_transcription.completed` | `transcript`: what the person said. A model that transcribes live also gives `delta` and `speakmux.transcript.partial` before it |
| `conversation.item.input_audio_transcription.failed` | The phrase could not be transcribed; the session goes on |
| `response.created` | The agent begins to answer |
| `response.output_audio_transcript.delta` | `delta`: a sentence that is spoken next |
| `response.output_audio.delta` | `delta`: the next audio, in base64. It comes faster than it plays |
| `response.done` | `status` is `completed`, `cancelled` or `failed`, with the reason in `status_details`. `speakmux` has `first_audio_ms`, the time from the start of the answer to its first sound, and `audio_ms`, the length of all of it |

`conversation.item.added`, `conversation.item.done` and the events about the parts of an answer come as in
OpenAI's API.

- **When the person speaks over the agent**, the gateway stops the answer. The app has audio that it has not played yet:
  on `speech_started`, stop playing it and send `conversation.item.truncate` with what was heard, so that the
  language model knows it too.
- **Echo.** A microphone that hears the agent makes it interrupt itself. Use headphones, a microphone with echo
  cancellation, or `interrupt_response` `false`.
- **A service without live transcription** works as well. The gateway then finds the pauses itself, by loudness, and
  sends each phrase as a clip. A loud noise can count as speech. A service that bills a least length for each request bills
  it for each phrase.
- **The answer is spoken sentence by sentence**, so it starts before the language model is done.
- **When the language model fails**, or no service can speak, that answer ends as `failed` and the session goes on.
- **What it costs.** The [usage log](#the-usage-log) has a row for each stretch that was transcribed and each piece that was
  spoken. The tokens of the language model are not counted.

## `GET /v1/models`

Lists every chain, then every voice agent, then every `provider/model`, each group in the order of its names:

```json
{
  "object": "list",
  "data": [
    {
      "id": "default-stt",
      "object": "model",
      "created": 1797402495,
      "owned_by": "speakmux",
      "speakmux": {"kinds": ["stt"]}
    },
    {
      "id": "groq/whisper-large-v3",
      "object": "model",
      "created": 1797402495,
      "owned_by": "groq",
      "speakmux": {"kinds": ["stt"]}
    }
  ]
}
```

- `owned_by` is `speakmux` for a chain or an agent, and otherwise the provider entry.
- `created` is the time the gateway started, in seconds since 1970. Providers do not say when a model
  was made.
- `speakmux` is a field of the gateway. `kinds` holds `stt`, `tts` or both, or `agent` for a voice agent.
- A name that could be a key written in the wrong place is left out. A request can still use it.

`GET /v1/models/{model}` gives one entry, for example `GET /v1/models/groq/whisper-large-v3`. A model
that is not in the list gets 404 `model_not_found`. No provider is asked for either answer, so a listed
model is one you configured and not one that was tested.

## `GET /v1/audio/voices`

Lists the voices of the text-to-speech model in the query. OpenAI has no such endpoint: the shape is
speakmux's own.

```sh
curl "http://127.0.0.1:8080/v1/audio/voices?model=groq/canopylabs/orpheus-v1-english" \
  -H "Authorization: Bearer $SPEAKMUX_GATEWAY_KEY"
```

For a `provider/model` the list holds its voices. This answer is shortened:

```json
{
  "object": "list",
  "data": [{"id": "troy", "name": "Troy", "languages": ["en"]}],
  "aliases": ["narrator"]
}
```

For a chain it holds the voices of each target:

```json
{
  "object": "list",
  "data": [
    {
      "target": "groq/canopylabs/orpheus-v1-english",
      "voices": [{"id": "troy", "name": "Troy", "languages": ["en"]}]
    }
  ],
  "aliases": ["narrator"]
}
```

- The `id` of a voice, or a name in `aliases`, is what a speech request sends as its `voice`.
  `languages` is empty when the provider does not say.
- `aliases` holds the names of the [voice aliases](configuration.md#voices) that have a voice, for any
  language, on at least one target a request to the model can reach, in the order of the names. For a
  chain that includes the targets of the chains in its `languages`, which `data` does not list. It is
  empty when there is none, and while `[voices]` has `enabled = false`. Every client with a gateway
  key can read these names, so an alias name is not a place for a secret; `speakmux check-config`
  hides a name that looks like one only because its report may be shared.
- The lists are read once, when the gateway starts; [cloned voices](providers/gnani.md#cloned-voices) are listed
  as they are now. An empty list means that the provider names no
  voices, or could not be asked. The gateway then does not check the voice of a request, and the
  provider decides. An alias that has no voice for such a target is still refused there, because the
  gateway never sends the name of an alias to a provider.
- A query without exactly one `model` gets 400 `invalid_request`. A speech-to-text model gets 400
  `chain_kind_mismatch`.

With the OpenAI Python SDK, which has no method for it:

```python
voices = client.get(
    "/audio/voices",
    cast_to=object,
    options={"params": {"model": "groq/canopylabs/orpheus-v1-english"}},
)
print([voice["id"] for voice in voices["data"]])
```

## `/passthrough/{provider}/...`

A provider's own API, for what the endpoints above do not have: an option of one provider, or an answer
in its own shape. The gateway puts the provider's key in place of yours and sends the request on
unchanged. `{provider}` is the name of the provider entry in the settings, and the rest is the path of
the provider's own API, as its documentation writes it:

```sh
curl "http://127.0.0.1:8080/passthrough/deepgram/v1/listen?model=nova-3&smart_format=true" \
  -H "Authorization: Bearer $SPEAKMUX_GATEWAY_KEY" \
  -H "Content-Type: audio/wav" \
  --data-binary @testdata/audio/en-weather.wav
```

It is off until it is turned on twice:

1. For the provider, with [`passthrough`](configuration.md#provider-entries-providersname). `"speech"` reaches the
   endpoints of the table, and `"all"` every path of the provider's API.
2. For the app's key, with **May use pass-through** under Access keys. Until then it gets 403
   `passthrough_not_allowed`. A key of `[server.auth]` may use it wherever it is on.

[pass-through.md](pass-through.md) has the steps and what to do when a call fails.

| Kind | What `"speech"` reaches |
| --- | --- |
| `deepgram` | `POST /v1/listen`, `POST /v1/speak`, `GET /v1/models`, `GET /v1/models/{id}` |
| `gemini` | `POST /v1beta/models/{id}:generateContent`, `POST /v1beta/models/{id}:streamGenerateContent`, `POST /v1beta/interactions`, `GET /v1beta/models`, `GET /v1beta/models/{id}`. Gemini makes text at the same addresses, so chat with its models is within reach too |
| `gnani` | `POST /stt/v3`, `POST /api/v1/tts/inference`, `POST /api/v1/tts/sse` |
| `groq` | Under `/openai/v1`: `POST /audio/transcriptions`, `POST /audio/translations`, `POST /audio/speech`, `GET /models`, `GET /models/{id}` |
| `openai` | The same under `/v1` |
| `openai_compatible` | The same after the entry's `base_url`: `/passthrough/{provider}/audio/speech` |
| `sarvam` | `POST /speech-to-text`, `POST /text-to-speech`, `POST /text-to-speech/stream` |

**The request.** Send the gateway key in `Authorization`, after `Bearer` or `Token`, or where the
provider's own library puts its key: `x-goog-api-key`, `X-API-Key-ID` or `api-subscription-key`. With `Authorization` there, it
alone counts. The methods are `GET`, `POST`, `PUT`, `PATCH`, `DELETE` and `HEAD`. The body is read whole
first, up to `max_request_bytes`. The path, the query and the body go on as you wrote them. These stay
behind: the gateway key, wherever a header repeats it, cookies, and headers that say where the request
came from or belong to its connection. A query that carries a key gets 400 `invalid_request`, because it
would be sent on.

**The answer** is the provider's, with its status, also when that is an error, and arrives as the provider
sends it. It must begin within `direct_deadline_ms`, and no pause may be longer than `idle_timeout_ms`. An
answer that breaks off ends without its end, so a client's library reports it. Cookies and headers for
browsers are taken out, and a browser runs nothing of an answer it opens. A redirect is not followed and
not passed on: it gives 502 `provider_error`.

**What it does not have:** no chain, no fallback, no retry, no cost, and no WebSocket: use
[`/v1/realtime`](#get-v1realtime) for live transcription. An entry of several keys uses the first, or each
in turn with `strategy = "round_robin"`. Its [proxy](proxies.md) counts here too.

A path that the entry does not reach, an entry without pass-through and a name that is no entry all get 404
`not_found`, and nothing is sent. So does a path with `..`, an empty part or an encoded slash.

The line of the request in the log has the `provider` and the `endpoint`, such as `/v1/models/{id}`, never
what stood in place of `{id}`, and `(other)` for a path only `"all"` reaches. When there was no answer to
pass on, `failure` says why. The usage log keeps the same with the app, the status, the time and the size of
the body each way, in a table of its own. Neither keeps the query, a header or a body.

## `GET /health`

Answers `{"status":"ok"}` with status 200, without a key. It says that the server runs. It does not
ask a provider.

## `GET /metrics`

Numbers about the requests, for a monitoring tool of whoever runs the gateway, as text in the format of
Prometheus. The path is there only while [`[metrics]`](configuration.md#metrics) is on, and a gateway key does not
open it: it answers programs on the same computer, or whoever sends the key of that section. Another computer
gets 403 `forbidden_host`, and a wrong key 401 `invalid_api_key`. [monitoring.md](monitoring.md) lists the numbers.

## Response headers

"Every answer" below is every answer to a valid HTTP request. A request that is not valid HTTP gets a
bare 400, and one whose request line and headers are over 64 KiB, or that has more than 100 headers, a
bare 431. Such an answer has no body and none of these headers, and is not in the log.

| Header | On which answers | What it holds |
| --- | --- | --- |
| `Content-Type` | Every answer | `application/json`, `text/plain; charset=utf-8` for a transcript as `text`, or the type of the speech |
| `X-Speakmux-Attempts` | Every answer | Every target that was tried, in order, as `provider/model` with `ok` or the [code](#errors) of its failure. Empty when none was tried |
| `X-Speakmux-Provider` | An answer from a provider | The provider entry that answered |
| `X-Speakmux-Model` | An answer from a provider | Its model |
| `X-Speakmux-Latency-Ms` | An answer from a provider | How long the call that answered took, in milliseconds. For text in pieces, the sum of the pieces. For streamed speech, the time to the first sound |
| `X-Speakmux-Streamed` | Streamed speech, and the text of a clip as events | `provider` when the provider sends the audio while it makes it, `pieces` when it gives finished audio |
| `X-Speakmux-Language` | Every answer, also an error, to a request whose chain was chosen and whose language is known | The language of the request: as you sent it, or as the configuration writes the one that was found or is the default. Absent when the `language` you sent does not have the form of a language code |
| `X-Speakmux-Ignored` | Speech | The fields of the request that the provider could not use and was not sent, separated by commas: `instructions`, then `language`. `language` is named only when you sent it. Absent when there are none |
| `Retry-After` | 429 and 503 | The seconds until a key that is out of quota is tried again. Absent when the gateway does not know |
| `X-Should-Retry` | 502 `provider_auth` | `false`: the same request will fail again |
| `WWW-Authenticate` | 401 | `Bearer` |
| `Allow` | 405 | The methods the endpoint answers |
| `Connection` | An answer given before the request body was read whole | `close`: the connection ends after this answer |
| `Content-Security-Policy` | The web page | What the page may load and talk to: only its own origin |
| `X-Content-Type-Options` | The web page | `nosniff` |
| `Referrer-Policy` | The web page | `no-referrer` |
| `Permissions-Policy` | The web page | The microphone for the page itself, and nothing else |
| `Cross-Origin-Opener-Policy` | The web page | `same-origin` |
| `Cross-Origin-Resource-Policy` | The web page | `same-origin` |
| `Cache-Control` | The web page | A year for a file under `/assets/`, whose name holds its hash; `no-cache` for every other file |
| `ETag` | The web page | A hash of the file. A request with a matching `If-None-Match` gets 304 |
| `Content-Encoding` | The web page | `br` when the browser takes Brotli and the file has a Brotli copy |
| `Vary` | The web page | `Accept-Encoding`, for a file with a Brotli copy |

A request that fell back to a second provider has this header:

```text
X-Speakmux-Attempts: first/whisper-large-v3 provider_auth, groq/whisper-large-v3 ok
```

- Equal attempts in a row are written once with their count: `groq/whisper-large-v3 provider_error x2`.
- A target that was skipped because it is [cooling down](routing.md#a-cooldown-after-a-quota-error) is
  not in the list.
- The value is at most 1024 bytes. When there is more, it ends with `, +N more`.
- The number of a key is not shown. A model that could be a key is written as `(model not shown)`.
- When the language chose another chain than the one you named, the attempts and `Retry-After` are those
  of the chain that ran.
- A `language` has the form of a code when it is at most 35 characters: 2 to 8 letters, then any number
  of parts of 1 to 8 letters or digits, each after a `-`, such as `hi` or `zh-Hans-CN`. Any other value is
  used as it is, but it is not repeated: it could be a secret sent in the wrong field.

To read a header with the OpenAI Python SDK, ask for the raw response:

```python
with open("testdata/audio/en-weather.wav", "rb") as audio:
    raw = client.audio.transcriptions.with_raw_response.create(
        model="groq/whisper-large-v3-turbo",
        file=audio,
    )
print(raw.headers["x-speakmux-attempts"])
print(raw.parse().text)
```

## The web page

The gateway serves its web page at `/`: open the address of `listen` in a browser, such as
`http://127.0.0.1:8080`. A `GET` of a path outside `/v1` and `/admin/api` is the page's when the page
has a file at that path, when the path is `/`, or when a browser asks for HTML, as it does when it
opens a page. Every other request goes to the API, so a mistyped path of an API client still gets 404
`not_found`.

The page is for whoever runs the gateway, and asks for the admin password. On the first start with
no password set, `speakmux serve` prints a setup link on standard error:

```text
No admin password is set yet. To choose one, open this link in a browser on this computer; it works once, within an hour:

    http://127.0.0.1:8080/setup#code=...
```

The code is after `#`, so the browser never sends it in a request, and the page removes it from the
address bar once read. It works once, for an hour; `speakmux web` gives a new one, which ends the last.
`speakmux admin reset-password --config <file>` sets a new password, read from the first
line of standard input, and signs out every browser.

The password and the sessions are kept in the store, a SQLite file next to the configuration file (see
[`[store]`](configuration.md#store)). The store keeps an Argon2id hash of the password and a SHA-256
of each session id, never either itself.

A build without the web app, made without running `cargo xtask web` first or without the feature
`web-ui`, answers `/` with a short page that says so. The API works the same either way.

While authentication is off, which is allowed only on a loopback address, the gateway answers only
requests that name this computer in `Host` (`localhost`, a name under `.localhost`, or a loopback
address, with any port), and refuses a browser's request marked `Sec-Fetch-Site: cross-site`, both with
403 `forbidden_host`. Without this, a web page of another site, open in a browser on the same computer,
could use the gateway through DNS rebinding or a form. `GET /health` is not checked.

## The admin API

The web page reads and changes the gateway through `/admin/api`. It is described in OpenAPI 3.1 in
[web/src/api/openapi.json](../web/src/api/openapi.json), generated from the code by
`cargo xtask gen-api`; CI checks that it is up to date. It is meant for the page, not for apps, and
may change between versions.

The [commands](commands.md) use it too, with a key of their own: see [Requests of the
commands](#requests-of-the-commands). Every other request to it is refused unless all of these hold:

- **It comes from this computer**, unless `[admin] allow_remote = true`: from a loopback address, with a
  `Host` (and an `Origin`, if it has one) that names this computer, and without a header that a proxy
  adds, such as `X-Forwarded-For`. Otherwise 403 `admin_not_local`. [`[admin]`](configuration.md#admin)
  has the rules, and says which proxies they do not catch.
- **A change comes from the page itself.** A `POST` must carry `X-Speakmux-Request: 1`, and either
  `Sec-Fetch-Site: same-origin` or an `Origin` that matches `Host`: otherwise 403
  `forbidden_origin`. A form or a page of another site cannot set either.
- **It is signed in**, except for the four requests below that sign in: otherwise 401
  `not_signed_in`.

| Request | What it does |
| --- | --- |
| `GET /admin/api/session` | Whether a password is set (`set_up`) and this browser is signed in (`signed_in`). |
| `POST /admin/api/setup` | Sets the first password with the setup code: `{"code", "password"}`. 409 `already_set_up` once one is set; 403 `setup_code_invalid` for a wrong, used or old code. |
| `POST /admin/api/sign-in` | Signs in: `{"password"}`. 401 `wrong_password`; 409 `not_set_up` before setup. |
| `POST /admin/api/sign-out` | Ends this browser's session. |
| `GET /admin/api/status` | The version, the address, how many services, routes and gateway keys, whether apps need a key, and the setup steps done. |
| `GET /admin/api/services` | Each provider entry: kind, address, models (each with the speech formats it makes, empty when any may be asked for, and whether it gives a transcription's timed segments and the time of each word), and its keys: each by its reference (`env:NAME` or `secret:NAME`), whether it is on and set, its last four characters, when it was added, its last test and the models that test listed (`models`: `read_at`, `per_key` and each model's `id`, `side` and `voices`; `null` when no test read a list). `proxy` of an entry, and of a key, is the proxy the file names for it, `direct` for none, or `null` when it names nothing. Never a key. |
| `GET /admin/api/proxies` | The outbound proxies: each `name` and `url`, whether it has a user name (`has_username`), the reference of its `password`, and whether that crosses the network unencrypted (`password_in_clear`); the proxy of `[network]` as `network`, `direct` for none, `null` when the file names none; and the variables that name a proxy in the gateway's environment, when that is what counts (`environment`). Never a password or a user name. |
| `GET /admin/api/routes` | Each chain with its steps, targets, strategies and time limits; for speech, its `default_voice`, `default_language`, routes for each language (`languages`) and the speech `formats` its services make together, empty when any may be asked for; for speech to text, whether every service of it gives timed `segments`, and whether `all`, `some` or `none` give the time of each word (`words`). |
| `GET /admin/api/voices` | The voice aliases, each with its display name and its voice for each target and language; whether `[voices]` is on; and `[language]`: `detect`, `enforce`, `min_share_percent` and the scripts it finds. |
| `GET /admin/api/health` | Each target of each route, available or resting, and while resting why and until when; and `model_offered`, whether the last test of its key listed its model, `null` when no test read a list or the service gives every key the same list (Gemini). |
| `GET /admin/api/metrics` | The owner's own monitoring: whether it is on (`enabled`), the `path` a tool reads, the reference of its `key`, and where the numbers are sent (`otlp`): `endpoint`, `interval_seconds`, `temporality`, the names of its `headers`, when they last arrived (`arrived_at`) and why the last sending did not (`problem`). Never a key. |
| `GET /admin/api/telemetry` | The [usage counts](telemetry.md) for the speakmux project: whether they are on (`enabled`) and whether the settings say either (`decided`), why none can be sent (`held`: `no_address`, `do_not_track`, `no_usage_log`, or `null`), what a `report` would say with the counts of the last seven days, the one that waits (`next`) and the last that arrived (`sent`), word for word. |
| `GET /admin/api/problems` | The configuration file as it is now on disk: its problems with line and column, warnings, unset keys, and whether it differs from the settings the gateway runs. A warning `model_not_offered` names a key of a route's target whose last test did not list the target's model. |
| `GET /admin/api/config` | The configuration file: the `version` on disk, the `running_version` the gateway runs, whether they are the same (`applied`), whether the page may change settings (`can_change`) and how many earlier versions Undo can go back to (`backups`). |
| `POST /admin/api/config/changes` | Makes a batch of changes, saves it and applies it: `{"version", "changes"}`, `version` being the `running_version`. See [Changing settings](#changing-settings). |
| `POST /admin/api/config/reload` | Applies the file as it is on disk, after a hand edit. |
| `POST /admin/api/config/undo` | Goes back to the file before the last save or undo: `{"version"}`. 404 `no_backup` when there is none. |
| `POST /admin/api/keys/test` | Tests a key with a call that costs nothing: `{"service", "key"}` for a key of a service, or `{"kind", "base_url", "key", "proxy"}` for one not saved yet, `proxy` being optional. The result is `works`, `rejected`, `unknown` or `not_offered`; a saved key's result is kept. A key that works comes with `models`, the models the service lists for it that the gateway can use (for `openai_compatible`, every model it lists), when the list could be read: Deepgram's are those of the key's projects, Gemini's are the same for every key (`per_key` is `false`). A saved key keeps its list in place of the last one. |
| `GET /admin/api/access-keys` | The access keys of apps, each by its number, name and last four characters, with when it was made and last used, whether it is on and whether it may use pass-through; whether apps need a key (`required`) and may stop needing one (`may_turn_off`, only on a loopback address); and the keys of `[server.auth]` by reference. Never a key. |
| `POST /admin/api/access-keys` | Makes a key for an app, on and without pass-through: `{"name"}`, 1 to 60 characters, unique without regard to case. 201 with the key as `secret`, the only answer that holds it. 409 `name_taken`, or `too_many_keys` past 100; 400 `invalid_name`. |
| `PATCH /admin/api/access-keys/{id}` | Renames a key, turns it off or on, or says whether it may call a [provider's own API](#passthroughprovider): any of `{"name", "on", "pass_through"}`. It counts from the next request on. 404 `not_found`. |
| `DELETE /admin/api/access-keys/{id}` | Deletes a key: 204. Its requests keep the name it had. |
| `GET /admin/api/cloned-voices` | The [cloned voices](providers/gnani.md#cloned-voices) (`voices`), each with its `id`, `name`, `service`, the `model` that speaks with it (`null` once the service is gone from the settings) and `created_at`; and the services that can make one (`services`), each with its `name`, `model`, `min_seconds`, `max_seconds` and `formats` of a recording. Never what the service speaks with. |
| `POST /admin/api/cloned-voices` | Makes a voice from a recording: a multipart form with `name` (1 to 60 characters, unique for the service without regard to case), `file`, `speaker_agreed`, which must be `true`, and `service`, which may be left out when only one can. 201 with the voice. Before anything is sent: 409 `speaker_not_agreed`, `name_taken`, or `too_many_voices` past 100; 400 `invalid_name`, `unsupported_format` or `clip_length`; 422 `no_cloning`. 502 `cloning_failed` says why the service made none. The usage log does not count it. |
| `DELETE /admin/api/cloned-voices/{id}` | Deletes a voice: 204. A request that names it is refused from the next one on. 404 `not_found`. |
| `GET /admin/api/local-models` | The speech models for this computer: the `folder`, the room left on its disk (`free_bytes`), whether this speakmux has the speech library (`built_in`), and each model with its `side`, `license` (`name`, `url`, `about`), `download_bytes`, `disk_bytes`, `memory_bytes` and `state`: `absent`, `waiting`, `downloading`, `unpacking`, `ready`, `broken` (a file is missing or was changed) or `failed`, with the reason as `problem`. `received_bytes` is how much of its download is here, also after one that broke off. |
| `POST /admin/api/local-models/{name}/download` | Starts a download, which goes on by itself, or from where an earlier one stopped: `{"license"}`, the name of the model's licence, which its owner was shown and agreed to. 202; it does nothing when the model is there. 409 `license_not_agreed`, or `no_local_speech` in a build without the library; 404 `not_found`. |
| `DELETE /admin/api/local-models/{name}` | Removes a model, or stops its download and deletes what came of it: 204, also when there was nothing. 500 `model_files_failed` names a file that could not be deleted. |
| `GET /admin/api/kinds` | The kinds of service the gateway can add, with their names, sides, whether they need a `base_url`, the models their manifest lists (`models`, each with its `side`) and whether a key test reads the key's own list (`lists_per_key`). |
| `GET /admin/api/activity` | The speech requests of the usage log, the newest first, 50 at a time: `from` and `to` (seconds since 1970, default the last 30 days), `side` (`stt`, `tts`), `outcome` (`ok`, `failed`), `service`, `source` (`app`, `playground`), `app` (the name of an app), `limit` (1 to 200) and `cursor`, the `next_cursor` of the page before. Each request names its `app`. |
| `GET /admin/api/activity/{id}` | One request with every attempt, in order. 404 `not_found` once it is removed. |
| `GET /admin/api/usage` | The sums of a range (`from`, `to`), in total, by service, by model, by app and by day; `offset_minutes` east of UTC (-1080 to 1080) sets where a day starts. Also the date of the oldest price used, how many requests were not kept, and the rupees to a dollar a price in rupees is converted at now (`inr_per_usd`) and by default (`default_inr_per_usd`). `passed` counts the calls to a provider's own API by service and app, which are in no other sum. |
| `GET /admin/api/usage.csv` | The requests of a range as CSV, one line each, at most 100 000. |
| `/admin/api/playground/*` | `models`, `voices`, `speech` and `transcriptions`, as under `/v1`, for the page's Speak and Listen, with no gateway key. An answer whose model has a known price carries `X-Speakmux-Cost-Usd`, the estimated cost in US dollars, and `X-Speakmux-Price-As-Of`, the date of the price. `realtime` is the WebSocket of [`GET /v1/realtime`](#get-v1realtime) for a signed-in admin, from the gateway's own page only. Its `session.updated` adds `speakmux.cost`: `usd_per_hour`, the estimated price of an hour, and `price_as_of`, its date, when the price is known. |

A value of a query that an endpoint does not take is refused with 400 `invalid_request`, and `param`
names the field.

### Requests of the commands

A gateway started with `speakmux serve` makes a key for each run and writes it to a file next to the
settings file that only its user can read. A command sends it as `Authorization: Bearer smxrun_...`. Such
a request needs no session, no `X-Speakmux-Request` and no origin. It must come from this computer, even
with `allow_remote` on: otherwise 403 `admin_not_local`. A key that is not the one of this run gets 401
`wrong_command_key`, whatever cookie comes with it. The key opens nothing under `/v1`.

Two requests are for the commands only; a browser gets 403 `commands_only`. They are not in the OpenAPI
description.

| Request | What it does |
| --- | --- |
| `POST /admin/api/stop` | Stops the gateway as Ctrl+C does. 202 with `shutdown_grace_ms`, how long requests in progress may still take. |
| `POST /admin/api/setup-link` | A new setup link as `link`, in place of the last one, or `null` once a password is set. |

### Changing settings

`POST /admin/api/config/changes` takes the version of the settings the gateway runs and a list of
changes, each an object with an `op`:

| `op` | Fields | What it does |
| --- | --- | --- |
| `add_service` | `name`, `kind`, `base_url`, `display_name`, `key` | Adds a provider entry with one key, after the last one |
| `remove_service` | `name` | Removes a provider entry and the prices `[prices]` sets for its models |
| `add_key` | `service`, `key` | Adds a key at the end of a service's `credentials`, or turns one on again |
| `remove_key` | `service`, `key` (`env:NAME` or `secret:NAME`) | Turns a key off: it leaves `credentials`; a key of the secrets file stays there |
| `add_route` | `name`, `side` (`stt` or `tts`), `targets` | Adds a route with one step that tries the targets, each `service/model`, in order, within 60 seconds for a request |
| `import_key` | `name`, `value` | Keeps `value` in the secrets file under `name`, the name of an environment variable, and writes `secret:NAME` in every place that has `env:NAME`, `[server.auth]` and `[billing.openai]` included |
| `service_display_name`, `route_display_name` | `service` or `route`, `display_name` | Sets the name the page shows, or removes it with `null` |
| `move_step` | `route`, `from`, `to` | Moves a step of a route, counted from 0 |
| `move_target` | `route`, `step`, `from`, `to` | Moves a target within a step |
| `add_target` | `route`, `step`, `target` (`service/model`) | Adds a target at the end of a step. Refused when the step has it |
| `replace_target` | `route`, `step`, `place`, `to` (`service/model`) | Puts a target in the place of the one at `place`, counted from 0 |
| `service_models` | `service`, `side` (`stt`, `tts`), `models` | Writes the service's `stt_models` or `tts_models`, or removes it with `null`, so the service serves every model its kind lists (none for `openai_compatible`) |
| `switch` | `route`, `switch` (`retry`, `fallback`, `health`), `on` | Writes `enabled` in that section of the route |
| `add_alias` | `name`, `display_name`, `voices` (each `{"target", "voice"}`, at least one) | Adds a voice alias |
| `remove_alias` | `name` | Removes an alias. Refused while a route's `default_voice` names it |
| `rename_alias` | `from`, `to` | Renames an alias, with its display name and every `default_voice` that names it |
| `alias_voice` | `alias`, `target`, `voice` | Sets an alias's voice for a target, or removes it with `null`. For a target with voices for each language it sets `default` |
| `alias_display_name` | `alias`, `display_name` | Sets the name the page shows, or removes it with `null` |
| `route_voice`, `route_language` | `route`, `voice` or `language` | Sets a speech route's `default_voice` or `default_language`, or removes it with `null` |
| `language` | `switch` (`detect`, `enforce`), `on` | Writes that field of `[language]` |
| `require_keys` | `on` | Writes `enabled` in `[server.auth]`: whether apps need a key. Turning it off is refused unless `listen` is a loopback address |
| `add_proxy` | `name`, `url`, `username`, `password` | Adds a table `[proxies.<name>]`; `username` and `password` may be left out |
| `proxy_address` | `name`, `url` | Sets a proxy's address |
| `proxy_sign_in` | `name`, `username`, `password` | Sets a proxy's user name and password, or removes what is left out |
| `remove_proxy` | `name` | Removes a proxy. Refused while anything names it, and the problem says what does |
| `network_proxy` | `proxy` | Writes `proxy` of `[network]`: a proxy's name, `direct`, or `null` to go by the environment |
| `service_proxy` | `service`, `proxy` | Writes `proxy` of a service, or removes it with `null` so that it goes by `[network]` |
| `service_passthrough` | `service`, `passthrough` (`off`, `speech`, `all`) | Writes `passthrough` of a service; `off` removes it |
| `key_proxy` | `service`, `key` (`env:NAME` or `secret:NAME`), `proxy` | Writes the key's proxy in `key_proxies`, or removes it with `null` so that it goes by its service |
| `metrics` | `on` | Writes `enabled` in `[metrics]` |
| `telemetry` | `on` | Writes `enabled` in `[telemetry]` |
| `metrics_key` | `key` | Writes the `key` that reading the metrics takes, or removes it with `null` so that only this computer is answered |
| `usage_rate` | `inr_per_usd` | Writes `inr_per_usd` in `[usage]`, kept to two decimals, or removes it with `null` so the default applies. It must be above 0 and at most 10000 |

A `key`, and the `password` of a proxy, is `{"env": "NAME"}`, `{"secret": "NAME"}` for a key already in the secrets file, or
`{"new_secret": {"name": "NAME", "value": "..."}}` for a key pasted on the page, which goes to the
secrets file. A value is never sent back.

The changes are made in order to the text of the file, which keeps its comments; the result is
checked and built as `speakmux serve` does, and only then written and applied. The answer gives the
new `version`, the settings that changed but need a restart (`restart_needed`) and how many earlier
versions are kept (`backups`). Nothing is written when:

- the file is not at `version`, because it was changed by hand: 409 `config_changed`, with the
  file's `version` now;
- a change finds nothing to change, such as a route that does not exist: 422 `invalid_change`;
- the result has problems, such as a service without a key or a route that names a service removed:
  422 `config_has_problems`, with each problem in `problems`, one line each as `check-config` prints
  it;
- the gateway does not run from a file it can reload: 409 `not_reloadable`.

A request in progress finishes with the settings it began with; the next one uses the new ones. The
health of a target carries over when its route, service, kind, address, key and model stay the
same. Each save, reload and undo logs one line with the kinds of change and the new version.

### The usage log

With `[usage] enabled` (the default; see [`[usage]`](configuration.md#usage)), the gateway keeps a row
for each request to `/v1/audio/transcriptions`, `/v1/audio/speech` and `/v1/realtime`, and their
three playground paths, once the request names a model. A conversation with a voice agent has a row for
each stretch that was transcribed and each piece that was spoken. A live transcription has one row, written when it is
over, with `live`, all its audio seconds, and as `first_ms` the time from its first audio to its first
words. A request refused before that, such as one without a valid gateway
key, is not kept. A row holds the time, whether an app or the playground sent it, the model as named
(or `(model not shown)` when it may be a key), the route, the service and model that answered, the
outcome code and status, the time taken, the audio seconds or the characters, the language, the
estimated cost, and the app whose key let it through: the number of an access key, or the name of
the variable of a key of `[server.auth]`. It never holds the text, the audio, the prompt, the voice,
a key or a header.

The cost is estimated for the attempt that answered, from the price of its model in its provider's
manifest: audio hours or millions of characters times the price. Failed attempts are not priced, a
minimum billed length per request is not modelled, and a model without a price has no cost. Treat
it as an estimate, as of the date of the price.

Logging never slows a request: a row waits in a queue of 1024, and when the queue is full it is
dropped and counted. Rows are written in batches, and rows older than `retention_days` are removed
at the start and every hour.

A password has 12 to 256 characters. One that is common, one character repeated, or that contains
`speakmux` is refused with 400 `weak_password`.

A session is the cookie `speakmux_session`: `HttpOnly`, `SameSite=Strict`, `Path=/`, and `Secure`
when `allow_remote` is on. It ends after 12 hours without a request, and 7 days after signing in
whatever happens. Setting a new password ends every session.

**Failed tries slow down.** After 5 failed sign-ins or setup codes in a row from one address, each
further try from it is refused with 429 `too_many_tries` and a `Retry-After` header for 1 second,
then 2, doubling up to 60. After 50 failures in an hour from all addresses together, every try waits
5 seconds after the last failure. A success forgets the address's failures. The counts are in memory
and start again with the gateway. Behind a proxy every client has the proxy's address, so they share
one count.

A sign-in counts as failed from the moment its password is checked, and the count is taken back when the
password is right. So sign-ins sent together get no more tries than sent one by one: of many at once from
one address, five are checked and the rest get 429, even if the password is right. A client that
disconnects before the answer has used its try. A request that tests no password, such as one with a
body that cannot be read, counts nothing.

At most two passwords are hashed at a time, and at most 16 requests are hashed or wait for their turn; one
more gets 429 `too_many_tries` with `Retry-After: 1`, and does not count as a failure.

## Errors

Every error has the shape of OpenAI's, except for a
[request that is not valid HTTP](#response-headers):

```json
{
  "error": {
    "message": "`speed` must be a number from 0.25 to 4.0",
    "type": "invalid_request_error",
    "param": "speed",
    "code": "invalid_request"
  }
}
```

Decide by `code`: it is stable. `message` is for people and may change. For a request that no target could
take as it was, it says what the target lacks, such as a speaking speed. `param` is the field at fault,
or `null`. No error holds text from a provider, except an answer of a
[provider's own API](#passthroughprovider), which is passed on as it is.

The log of the gateway has a line for each attempt, with its code and the status the provider answered
with. When the gateway itself refused to send the request, for a text that needs too many pieces for
example, the line says why. What a provider said is in the log only while the operator has
[`log_provider_messages = true`](configuration.md#server). To find the cause of a provider's refusal,
turn that on, start the gateway again, and send the request again.

The line of the request has the `model` you named, the `language` when it is known, and the `chain` that
ran when the language chose another. A `language` without the form of a code is written as
`(language not shown)`.

| Code | Status | `type` | What it means | What to do |
| --- | --- | --- | --- | --- |
| `invalid_api_key` | 401 | `authentication_error` | The request has no valid gateway key, or one to `/metrics` has not the key of `[metrics]` | Send one of the gateway's keys, not a provider's |
| `model_not_found` | 404 | `invalid_request_error` | `model` is neither a chain nor a `provider/model` this endpoint serves | Take a name from `GET /v1/models`, and look at its `kinds` |
| `invalid_request` | 400 | `invalid_request_error` | A field is missing or has a value the endpoint does not take, the body cannot be read, or a provider refused the request as invalid | Correct the field in `param`. When `param` is `null` and `X-Speakmux-Attempts` is not empty, a provider refused it: the operator finds its reason in the log with `log_provider_messages` on |
| `unsupported_format` | 400 | `invalid_request_error` | The audio format is not known, or no target takes or gives it | Send or ask for another format |
| `unsupported_language` | 400 | `invalid_request_error` | No target supports the language of the request. The message says when you did not send that language: it was found from the script of the text, or is the default of the chain | Use another language or model, or send `language` when the gateway took the wrong one |
| `unsupported_capability` | 400 | `invalid_request_error` | No target has what the request asks for, such as the voice or a speed | When `param` is `voice`, take one from `GET /v1/audio/voices`. Otherwise `param` is `null`: leave out what the message says the model lacks, such as the speed |
| `chain_kind_mismatch` | 400 | `invalid_request_error` | `model` is a chain for the other direction, such as a text-to-speech chain in a transcription. In those requests a `provider/model` for the other direction gets `model_not_found`; only `GET /v1/audio/voices` gives this code for it too | Use a chain of the right kind |
| `input_too_large` | 413 | `invalid_request_error` | The body is over `max_request_bytes`, or the clip or the text is over the limit of every target | Send less |
| `provider_quota` | 429 | `rate_limit_error` | Every key that was tried is out of quota | Wait for the time in `Retry-After`, then try again |
| `provider_auth` | 502 | `api_error` | The provider refused the gateway's key for it, now or at an earlier request: then `X-Speakmux-Attempts` names no call. Your key is fine | Do not repeat it. The operator must correct the provider's key |
| `provider_error` | 502 | `api_error` | The provider failed, could not be reached, or gave an answer that cannot be used. When `param` is `model`, a model for the gateway's own computer is not downloaded | Try again later. For a missing model, the operator runs `speakmux model get` |
| `chain_exhausted` | 503 | `api_error` | The targets failed for different reasons, or every one answered that it does not know its model (status 404), which the attempts show as `invalid_request` | Read `X-Speakmux-Attempts`. With `Retry-After`, wait for that time. When every attempt is `invalid_request`, the operator must correct the models of the chain |
| `provider_timeout` | 504 | `api_error` | No target answered before the deadline | Try again, send less, or raise the deadline of the chain |
| `not_found` | 404 | `invalid_request_error` | No endpoint has this path | Check the base URL: it ends with `/v1` |
| `method_not_allowed` | 405 | `invalid_request_error` | The endpoint does not answer this method | Use a method of the `Allow` header |
| `request_timeout` | 408 | `invalid_request_error` | The body of the request did not arrive in time | Try again. For slow links, raise `body_read_timeout_ms` |
| `forbidden_host` | 403 | `permission_error` | Authentication is off, and the request names a host that is not this computer, or a browser sent it from a page of another site. Or it is for `/metrics` from another computer while `[metrics]` has no `key` | Call the gateway as `localhost` or a loopback address, from this computer. To reach it under another name, turn authentication on |
| `forbidden_origin` | 403 | `permission_error` | A page of another site tried to open a [live session](#get-v1realtime) | Open it from a program or a server, which sends no `Origin` |
| `too_many_sessions` | 429 | `rate_limit_error` | `max_sessions` live sessions are open | Try again when one has ended, or raise `max_sessions` |
| `session_expired` | 408 | `invalid_request_error` | A live session reached `max_session_seconds`, or got no audio for `client_idle_seconds`. It comes as an `error` event, not as a status | Open another one |
| `passthrough_not_allowed` | 403 | `permission_error` | The gateway key may not call a [provider's own API](#passthroughprovider) | Use a key of `[server.auth]`, or one that may |

The admin API of the web page has codes of its own, listed under [The admin API](#the-admin-api).

A 4xx from the table can come from the request itself, before any provider is called, or from the
targets. `X-Speakmux-Attempts` tells the two apart: it is empty for the first.

A target that refuses a request by its limits is not called. When other targets are called and fail,
the code comes from those calls. [routing.md](routing.md#how-a-request-without-an-answer-ends) has the exact rules.

A client that is still sending a large body when the gateway refuses it may see its connection reset
instead of the answer. The gateway goes on reading for up to a second to avoid that.

## Retries

The gateway retries a failed call itself, and then tries the next target of the chain. The OpenAI
Python SDK repeats a request too: by default twice, after a connection error and after the statuses
408, 409, 429 and 500 or above. Both together multiply. With the defaults on both sides, one request to
a model with one key that answers 500 each time causes six calls to the provider: two for each of three
requests.

- Set `max_retries=0` in the SDK and leave the retries to the gateway, or set it to 1 when the
  connection to the gateway itself can fail.
- The SDK waits for the time in `Retry-After` when that is at most two minutes, and does not repeat the
  request when it is longer. The call of your program takes that much longer.
- The SDK does not repeat an answer with `X-Should-Retry: false`, so a `provider_auth` is not repeated.
  The gateway then sets the rejected key aside for `auth_cooldown_ms`. While only rejected keys are left,
  later requests get the same answer without a call to the provider.

This was checked with version 3.69.1 of the SDK.

## What is not supported

- **For voice agents**: tools, telephone calls, a greeting before the person speaks, and models that take speech and
  answer with speech by themselves.
- **Language detection of a clip** by the gateway. Without `language`, the provider decides. For speech
  the gateway knows a language only by its script: Hindi in Latin letters is not found.
- **The formats** `aac` for speech, and `srt` and `vtt` for transcripts.
- **Other endpoints of OpenAI**, such as translations, chat or files. They get 404 `not_found`. What a
  provider has of them is reached at its [own API](#passthroughprovider).
- **Calls from a web page of another origin.** The gateway sends no CORS headers.
