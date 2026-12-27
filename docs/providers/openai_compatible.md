# OpenAI-compatible server

Use the kind `openai_compatible` for any server that speaks the OpenAI audio format: a speech server you run
yourself, or a vendor that has no page here yet.

| | |
| --- | --- |
| Speech to text | `POST /audio/transcriptions` of the server, with the models you name |
| Text to speech | `POST /audio/speech` of the server, with the models and voices you name |
| Live transcription | None |
| Cost | Whatever your server costs. speakmux knows no price for it unless you give one in [`[prices]`](../configuration.md#prices) |
| Good to know | **No self-hosted server has been tried with speakmux yet.** The code is tested, but try your own server before you rely on it, and tell us in an issue how it went |

## Configure it

A provider entry of this kind needs a `base_url`, a credential, and the models
a client may name directly. The adapter cannot ask the server for its models,
so you list them, once for each side:

```toml
[providers.server]
kind = "openai_compatible"
base_url = "http://127.0.0.1:8000/v1"
credentials = ["env:SERVER_KEY"]
stt_models = ["whisper-small"]
tts_models = ["piper-en"]
```

A client then sends `server/whisper-small` or `server/piper-en` as its `model`. A
chain may name any model of the entry, also one that is not in a list. For a
server that needs no key, set the variable to any text: an entry of this kind
needs a credential.

The gateway knows no limits for these models. It sends the server a clip or a
text of any size, up to `max_request_bytes`, and never splits text for it. The
server decides, and its refusal is treated as any provider's is: see
[Errors](#errors).
[configuration.md](../configuration.md) describes every field.

`speakmux provider add openai_compatible` writes such an entry for you:

```sh
speakmux provider add openai_compatible --name server \
  --base-url http://127.0.0.1:8000/v1 --stt-model whisper-small
speakmux transcribe recording.wav --model server/whisper-small
```

From inside the Docker image, `127.0.0.1` is the container itself:
[docker.md](../docker.md#who-can-reach-it) has the address of a server on your computer.

## The base URL

The base URL is the part of the address before `/audio`. For a server that
serves `https://speech.example.com/v1/audio/transcriptions`, the base URL is
`https://speech.example.com/v1`.

- It may end with a `/` or not. Both give the same requests.
- A path is kept: `https://api.example.com/openai/v1` gives
  `https://api.example.com/openai/v1/audio/speech`.
- The adapter keeps a query on every request, for servers that need one. The
  configuration file refuses a `base_url` with a query, because it can hold a
  key, so this is open only to code that uses the adapter directly.

## What the adapter sends

The credential is sent as `Authorization: Bearer <credential>` on every
request. Whitespace around it, such as a line end from an environment file, is
removed first. What is left may hold visible ASCII characters (letters,
digits and punctuation), with spaces and tabs between them. A credential that
is empty, or that holds a line end in its middle, another control character
or any character outside ASCII, cannot be sent: the request fails with
`provider_auth` and nothing goes to the server.

Speech to text is a multipart form:

| Field | Value |
| --- | --- |
| `file` | The clip, named `audio.<extension>` with its media type. |
| `model` | The model you named. |
| `response_format` | `json` for text only; `verbose_json` for segment or word timings. |
| `language` | The language hint, when the request has one. |
| `prompt` | The prompt, when the request has one. |
| `timestamp_granularities[]` | `word` and `segment`, when word timings are asked for. |

Text to speech is a JSON body:

| Field | Value |
| --- | --- |
| `model` | The model you named. |
| `input` | The text to speak. |
| `voice` | The voice you named. |
| `response_format` | The name of the output format, from the table below. |
| `instructions` | How to speak the text, when the request has them. Left out for a vendor that takes none, and the answer of the gateway then names them in `X-Speakmux-Ignored`. |
| `speed` | The speaking speed, only when the request sets one. Left out for a vendor without a speaking speed: see [What a vendor does not support](#what-a-vendor-does-not-support). |

The format has no field for the language of the text, so none is sent, and the
answer of the gateway names `language` in `X-Speakmux-Ignored`. It has
no confidence score, so a transcript never carries one.

## Output formats

The adapter sends one fixed name for each output format:

| Output format | `response_format` sent |
| --- | --- |
| WAV | `wav` |
| MP3 | `mp3` |
| FLAC | `flac` |
| Ogg | `ogg` |
| Opus | `opus` |
| WebM | `webm` |
| MPEG-4 audio | `m4a` |
| 16-bit PCM | `pcm` |

Servers differ in which of these names they accept. OpenAI itself defines
`wav`, `mp3`, `flac`, `opus`, `pcm` and `aac`, and has no `ogg`, `webm` or
`m4a`; another server may accept fewer or more. A server that does not know a
name rejects the request, and speakmux reports its error.

PCM has one sample rate per vendor. The format has no field that asks for a
rate, so the server returns the rate it always returns. The vendor's provider
tells the adapter that rate. When it names none, the adapter takes 24000 Hz,
the rate OpenAI returns. A request for PCM at any other rate fails with the
error code `unsupported_format`, names the supported rate, and is not sent.
The audio that comes back is labelled with the vendor's rate.

## What the adapter reads

A transcription answer must be a JSON object with a `text` field that is a
string. `duration` may be a number or a string that holds one; it must not be
negative.

When only the text was asked for, a language, a duration, a segment list or a
word list that the adapter cannot read is left out and the transcript is
still returned. When segment or word timings were asked for, an answer with
such a part is reported as `provider_error`.

## Voices

The OpenAI format has no endpoint that lists voices. A named vendor's provider
carries a fixed list for each of its models, and returns the list of the model
you ask about. The model name must match exactly; for any other name the list
is empty. A server you configure yourself has an empty list for every model:
pass the voice name your server expects. An empty list is not an error.

## What a vendor does not support

A vendor's provider can list what the vendor lacks: a language hint, a prompt,
segment timings, word timings, a speaking speed, a voice list, or an output
format. A request that needs one of these fails with the error code
`unsupported_capability` and is not sent to the vendor. A server you configure
yourself has no such list, so every request is sent and the server decides.

Instructions are treated differently. A vendor that takes none is sent the
request without them, and the request is not refused.

A speaking speed has one exception. A speed of exactly 1.0 asks for the
normal pace, so a vendor without a speaking speed is still sent the request,
without the `speed` field. Any other speed is refused, however close to 1.0
it is. A vendor that supports a speed is sent the speed as it is, 1.0
included.

Segment and word timings come in the same `verbose_json` answer. A vendor that
lists segment timings as unsupported therefore also refuses word timings. The
reverse does not hold: a vendor can refuse word timings and still give
segments.

## Errors

| The server answers | speakmux reports |
| --- | --- |
| 401 or 403 | `provider_auth` |
| 402 or 429 | `provider_quota` |
| 413 | `input_too_large` |
| 400, 404 or 422 | `invalid_request` |
| Any other failure status | `provider_error` |
| No answer in time | `provider_timeout` |
| No connection | `provider_error` |
| Success with a body that is not a transcript, or JSON where audio was expected | `provider_error` |

An error answer of any status may carry a `retry-after` header: a server sends
one with a 503 as well as with a 429. When the header gives whole seconds, the
error holds that wait. A header in any other form, such as a date, is left
out.

The adapter's error message is the server's own `error.message` when the body
has the OpenAI error shape, and `HTTP <status>` otherwise. If the server repeats
the credential in its message, speakmux replaces it with `[redacted]`. A client
of the gateway never sees this message: it gets the code with fixed text. The
message is written to the log only with `log_provider_messages = true`. See
[api.md](../api.md#errors).

## Status

The adapter is also the shared code for named vendors. A vendor that copied the OpenAI API has its own provider,
with its own page, manifest and tests. That provider is a few lines that build this adapter with the vendor's base
URL and options.

The statuses of a named vendor are on that vendor's page and in its row of
[PROVIDERS.md](../../PROVIDERS.md). They are checked against that vendor's own
recorded and live responses.

Every capability of `openai_compatible` itself is `planned`, and nothing in
its own row has been verified. The adapter code is tested, but no self-hosted
server has been tested with it, and each server supports a different part of
the format. What a named vendor's tests show holds for that vendor only. Treat
a server you configure yourself as untested until you have tried it.

## Terms

speakmux has no terms for this provider. The terms that apply are those of the
server you point it at: your own for a self-hosted server, or the vendor's.
