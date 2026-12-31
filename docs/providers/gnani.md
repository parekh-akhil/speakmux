# Gnani

[Gnani](https://gnani.ai) turns speech into text with Prisma and text into speech with Timbre, in ten Indian
languages.

| | |
| --- | --- |
| Speech to text | `prisma-v3.0` and `prisma-v2.5`, for clips of at most 30 seconds |
| Live transcription | Both Prisma models, up to 15 minutes a session |
| Text to speech | `timbre-v3.0` with 34 voices and `timbre-v2.5` with 42, as WAV, PCM, MP3 or Opus |
| Cloned voices | `vachana-vc-v1` speaks with a voice made from a recording of 5 to 30 seconds. Not tried with Gnani itself yet. See [Cloned voices](#cloned-voices) |
| Languages | Bengali, English, Gujarati, Hindi, Kannada, Malayalam, Marathi, Punjabi, Tamil and Telugu |
| Cost | ₹20 an hour of audio and ₹18 for 10,000 characters of speech, before GST; a new account gets 5,000 credits, worth ₹5,000. See [Models](#models) |
| Good to know | Gnani takes [one request at a time](../../KNOWN_ISSUES.md#gnani-allows-one-request-at-a-time) on a key, and gives no word times or segments. Put another provider after it in your route |

## Get a key

1. Sign in to Gnani's API dashboard at <https://app.gnani.ai/voice>. Gnani's
   billing page, read on 2026-12-21, says a new account gets 5,000 credits
   once (a credit is one rupee); it does not say whether they expire.
2. Create an API key in the dashboard.
3. Give the key to speakmux as the credential of the entry:

   ```toml
   [providers.gnani]
   credentials = ["env:GNANI_API_KEY"]
   ```

   It is sent in the header `X-API-Key-ID`, never in the URL.

`speakmux provider add gnani` does step 3 for you: it asks for the key, tests it at no cost and saves it. Then
try it. Both commands are paid calls:

```sh
speakmux say "Hello from speakmux." --out hello.wav --model gnani/timbre-v3.0 --voice Avinash
speakmux transcribe hello.wav --model gnani/prisma-v3.0
```

An app names the same models, or a route that has them. The base URL is `https://api.vachana.ai`. It is fixed:
an entry of the kind `gnani` refuses a `base_url`.

## Models

Prices and limits were read from Gnani's
[limits and billing page](https://docs.gnani.ai/resources/limits-and-billing)
on 2026-12-21. They are before GST and were not measured.

| Model | Kind | Price | Limit |
| --- | --- | --- | --- |
| `prisma-v3.0` | Speech to text | ₹20 an hour | 30 seconds a clip; 15 minutes a live session |
| `prisma-v2.5` | Speech to text | ₹20 an hour | 30 seconds a clip; 15 minutes a live session; Gnani's default |
| `timbre-v3.0` | Text to speech | ₹18 per 10,000 characters | 2,048 characters a request |
| `timbre-v2.5` | Text to speech | ₹18 per 10,000 characters | 2,048 characters a request |
| `vachana-vc-v1` | Text to speech with a [cloned voice](#cloned-voices) | ₹18 per 10,000 characters, read on 2026-12-31 | 2,048 characters a request; 5 to 30 seconds for a recording |

The prices are in rupees. The usage log turns them into dollars at
`inr_per_usd` of [`[usage]`](../configuration.md#usage), 92.37 unless you set
it, and keeps the rate with each estimate.

The ten languages are Bengali, English, Gujarati, Hindi, Kannada, Malayalam,
Marathi, Punjabi, Tamil and Telugu, named `bn-IN`, `en-IN`, `gu-IN`, `hi-IN`,
`kn-IN`, `ml-IN`, `mr-IN`, `pa-IN`, `ta-IN` and `te-IN`
([Indian languages](https://docs.gnani.ai/resources/indian-languages)). The
speech models also speak Hinglish, `hi-en`. A request may name a language
without its region: speakmux sends `hi` as `hi-IN`.

Gnani allows one request a second and one at a time on a key. speakmux does
not pace requests: a second request that comes too soon gets Gnani's 429,
which a chain moves past.

## Speech to text

A clip is sent in one multipart request, `POST /stt/v3`, as `audio_file`,
with `language_code` and `format=transcribe`, so that figures come back
written as figures. WAV, MP3, FLAC, Ogg, Opus and MPEG-4 audio are sent as
they are. Raw PCM and WebM are refused with `unsupported_format` before
anything is sent.

A clip may be at most 30 seconds long. The gateway refuses a longer WAV clip
before it calls Gnani, and a chain moves on to its next target. For another
format the gateway cannot tell the length, so the clip is sent, and Gnani's
`MAX_AUDIO_DURATION_EXCEEDED` is reported as `input_too_large`, which a chain
moves past too.

What the answer gives:

| Field | From Gnani's answer |
| --- | --- |
| Text | `transcript` |
| Language | `detected_language_code`, else the language that was sent |

Gnani's REST endpoint gives no word timings, no segments, no confidence and
no duration. A request for words or segments (`verbose_json`, with any
granularity or none) is refused with `unsupported_capability` before
anything is sent, so a chain moves on to a provider that has them. So the
language Gnani found does not reach a client in the answer: its `json` and
`text` forms carry the text alone. An answer with `success: false`, or with `truncated:
true`, is reported as `provider_error`, since the text would be incomplete.

### The two models

`prisma-v3.0` takes key terms and finds the language when none is named;
`prisma-v2.5` does neither. With `prisma-v2.5`, a request with no language
or with a prompt is refused with `unsupported_capability` before anything
is sent.

With `prisma-v3.0`, a request with no language sends `indic-auto`, and the
answer gives the language Gnani found.

### Prompt

Prisma takes no free-text prompt. `prisma-v3.0` takes key terms: words it
should expect, such as names. speakmux splits the prompt at commas and line
ends, trims each part, drops empty ones and sends the terms as `keyterms`,
joined with commas. Gnani takes up to 200 terms, and they cost nothing
extra.

## Live transcription

A [live transcription](../api.md#get-v1realtime) is a WebSocket at
`/stt/v3/stream`, for both models. It is built from
[Gnani's page](https://docs.gnani.ai/api/STT/stt-websocket), read on
2026-12-24. No run of it through the gateway is recorded yet; see
[How it was tested](#how-it-was-tested). `prisma-v2.5` can take more than four seconds after the end
of an utterance to give its words, so speakmux waits up to ten.

| speakmux | Gnani |
| --- | --- |
| The settings | Headers: `language_code`, `format=transcribe`, `model`, `keyterms` and `x-sample-rate`, with the rules of a clip: `prisma-v2.5` needs a language and takes no key terms |
| The audio | 16-bit PCM at 8000 or 16000 Hz, in messages of exactly 1,024 bytes. Another rate is brought to 16000 |
| The pace | About the speed of speech, as Gnani asks: audio that waited, or that an app sends at once, goes at most a quarter faster |
| `turn_detection` with a silence | `x-min-silence-ms`, from 100 to 2000; a silence outside that is brought to the nearer end |
| `turn_detection: null` | Gnani still finds the utterances itself. speakmux gathers them into one phrase until the app commits |
| `input_audio_buffer.commit` | `commit`. When nothing was left to say, the phrase is complete after 1.5 seconds, and after 10 when Gnani heard speech and gives no words for it |
| Settled words | `transcript`, each utterance whole |
| Nobody sends audio | `x-idle-timeout-sec` of 900, the longest there is; `client_idle_seconds` ends the session earlier |

There are no words before an utterance is over, so an app that shows words
early gets none from Gnani, and there are no times of words. A session ends
after 15 minutes, and before that speakmux
[goes on in a new one](../routing.md#live-transcription). Gnani allows 20 sessions at once.

## Text to speech

Speech is asked for with `POST /api/v1/tts/inference`, the text, model,
voice, language and audio settings as JSON. The answer is the audio itself.

A request with no language is sent with `language: auto`, and Gnani finds
the language from the script.

### Voices

The voice list is fixed in code. `GET /v1/audio/voices?model=<entry>/<model>`
lists it.

- `timbre-v3.0` has the 34 voices named on Gnani's
  [speech page](https://docs.gnani.ai/api/TTS/tts-inference), and each speaks
  every language. Gnani's voices page lists only 13 of them. The first is
  `Avinash`.
- `timbre-v2.5` has the 42 voices of the
  [voices page](https://docs.gnani.ai/api/TTS/available-voices), each with a
  language it speaks best, which the list gives; another language works at
  lower quality.

A voice name goes to Gnani as it is written, letter case included. A voice
that is not in its model's list is refused with `unsupported_capability` and
nothing is sent. For a model not in the manifest the voice is passed on as it
is.

Instructions are not sent. The answer names them in `X-Speakmux-Ignored` (see
the [API](../api.md)).

### Output format

| Format | Sent to Gnani |
| --- | --- |
| WAV | `container=wav`, `encoding=linear_pcm`, 24000 Hz |
| PCM, 16-bit | `container=raw`, `encoding=pcm_s16le`, at the rate asked for |
| MP3 | `container=mp3`, 128 kbit/s, 24000 Hz |
| Opus | `container=ogg`, `encoding=oggopus`, 48000 Hz |

PCM is sent only at 8000, 16000, 22050, 24000, 44100 or 48000 Hz; any other
rate is refused with `unsupported_format`. FLAC, Ogg Vorbis, WebM and MPEG-4
audio are refused with `unsupported_capability`. In each case nothing is
sent.

### Streamed speech

For [streamed speech](../api.md#streamed-speech) the same body goes to
`POST /api/v1/tts/sse`, whose answer is events: `start`, a `chunk` for each
part of the audio in base64, and `complete`. speakmux passes each part on as
it arrives (`X-Speakmux-Streamed: provider`). An `error` event, or an answer
that ends without `complete`, is a failure.

| Format | Sent to Gnani |
| --- | --- |
| WAV | As PCM at 24000 Hz; speakmux writes the header of the file |
| PCM, MP3 | As without streaming |
| Opus | Not streamed: Gnani sends it in one piece at the end, so the whole answer is asked for |

The events are those of
[Gnani's page](https://docs.gnani.ai/api/TTS/tts-sse), read on 2026-12-24,
which does not show what an `error` event holds. The live run of 2026-12-24
had the `start`, `chunk` and `complete` events of that page.

### Speaking speed

A speed from 0.8 to 1.2 on `timbre-v3.0`, or from 0.85 to 1.15 on
`timbre-v2.5`, is sent as `speed`. A speed of exactly 1.0 is not sent. Any
other speed is refused with `unsupported_capability` before anything is
sent.

### Long text

Gnani takes at most 2,048 characters a request. The gateway splits longer
text into pieces within that limit and joins their audio; `[chunking]` in the
[configuration](../configuration.md#chunking) holds its settings.

## Errors

Gnani's errors come in six shapes; speakmux reads the message from any of
them and maps them by status, and a 400 by its code:

| Status | Gnani's meaning | speakmux reports |
| --- | --- | --- |
| 401, 403 | Key missing or wrong, or not allowed for this service | `provider_auth` |
| 402, 429 | Out of credit, or too many requests | `provider_quota` |
| 400 `MAX_AUDIO_DURATION_EXCEEDED` | Clip over 30 seconds | `input_too_large` |
| 400 `UNSUPPORTED_AUDIO_FORMAT`, `AUDIO_CONVERSION_ERROR` | Audio it cannot read | `unsupported_format` |
| 400 `INVALID_LANGUAGE_CODE`, `MODEL_UNSUPPORTED_LANGUAGE` | Language it does not have | `unsupported_language` |
| Any other 400, 422 | Bad request | `invalid_request` |
| Any other | Gnani's own failure | `provider_error` |

A client gets the code and a fixed message, never Gnani's text. Gnani says it
sends no `retry-after` header with a 429; when one is sent, speakmux passes
its wait on.

## Test a key

The web page's key test sends a transcription request with no clip. Gnani
checks the key first, so a key it does not know gets a 401 and one it knows
gets a 422 for the missing clip, which speakmux reads as a working key. The
request transcribes nothing and costs nothing. Gnani lists no models, so the
test shows none.

## Not supported

- Gnani's batch API, and its WebSocket speech.
- Word timings, segments and confidence, as above.
- Raw PCM and WebM clips, and FLAC, Ogg Vorbis, WebM and MPEG-4 audio for
  speech.

## Cloned voices

A cloned voice is made from a recording of one person, and `vachana-vc-v1` speaks any text with it. It is built from
[Gnani's pages](https://docs.gnani.ai/api/VC/quickstart), read on 2026-12-31, and tested with answers written by
hand from them. **No call to Gnani itself is recorded yet**, so nobody has checked how it sounds.

**Clone only the voice of someone who agreed to it.** Gnani asks for that, and speakmux makes no voice until you say
so. A cloned voice can say anything, so agree with the person what it will be used for.

1. Make one on the web page under **Cloned voices**, or with `speakmux voice clone Asha --file asha.wav`. The
   recording is WAV or MP3, 5 to 30 seconds of one person with no music or other voices behind them.
2. Name the model and the voice in a request:

   ```sh
   speakmux say "Good morning" --out morning.wav --model gnani/vachana-vc-v1 --voice Asha
   ```

An app does the same with `model` and `voice` in [`POST /v1/audio/speech`](../api.md). In a route, give
`gnani/vachana-vc-v1` its voice in a [voice alias](../configuration.md#voices); a voice that was deleted is
refused there, and the route goes on to its next target.

| | |
| --- | --- |
| Languages | Gnani does not say which ones a cloned voice speaks. Its example is Hindi. Try yours before you rely on it |
| Speed and instructions | Gnani takes neither with a cloned voice. A speed other than 1.0 is refused; instructions and a language are left out, and the answer says so in `X-Speakmux-Ignored` |
| Formats and streaming | As for Timbre |
| Cost | Speech costs what Timbre's does. Gnani says the price of making a voice is still to be decided |
| "Lacks access" (403) | Gnani turns voice cloning on for each key. Ask them when yours is refused |

What is kept, and where:

- The recording goes to Gnani in one request. speakmux does not keep it. Gnani's pages do not say whether Gnani does.
- Gnani answers with an embedding, about 2 KB that describe the voice, and keeps no voice under a name. speakmux
  keeps the embedding in `speakmux.db`, which only your user can read, and sends it with each request for speech.
  Whoever has it and a key of Gnani can speak with the voice, so treat the file and its backups as you would the
  recording.
- No answer of the gateway and no line of its log holds the embedding. Deleting the voice overwrites it in the file.
  A copy of the file that you made before still has it.
- Voice cloning is not among the requests an app may [pass through](../api.md#passthroughprovider), because that
  would go around the question whether the speaker agreed.

## How it was tested

Gnani's API, Vachana, is not in the OpenAI audio format, so speakmux reaches it through an adapter of its own,
the kind `gnani`. The adapter is built from Gnani's documentation at <https://docs.gnani.ai>, read on 2026-12-21.
Its live tests ran against Gnani itself, last on 2026-12-24, and the test suite replays the answers they saved.
The live tests of live transcription passed that day on both models. Streamed speech passed its live test, and
its run through the gateway is still to be reported, so it is `partial` in [PROVIDERS.md](../../PROVIDERS.md),
which gives the status of each capability.

### What the live run checked

The live tests ran on 2026-12-21, when all 15 passed, and again on 2026-12-24
with recording on and a test of streamed speech:

| What | Checked with |
| --- | --- |
| Transcription | `prisma-v3.0`, the English clip |
| Language hint | `prisma-v3.0`, the English, Hindi and Gujarati clips; `prisma-v2.5`, the English clip |
| Language found | `prisma-v3.0`, the same three clips with no language |
| Prompt | `prisma-v3.0`, `en-names.wav` with one key term; whether it improves the spelling was not measured |
| Clip over 30 seconds | Gnani's refusal is read as `input_too_large` |
| Speech | `timbre-v3.0` with `Avinash` in English, Hindi and Gujarati; `timbre-v2.5` with `Falak` in English |
| Voices | Each of the 34 voices of `timbre-v3.0` spoke; of `timbre-v2.5` only `Falak` was called |
| Speed | 1.2 on `timbre-v3.0` |
| Formats | WAV, PCM at 24000 Hz, MP3 and Opus on `timbre-v3.0` |
| Streamed speech | An English sentence on `timbre-v3.0` |
| Errors | A key Gnani does not know, and a model it does not have |
| Key test | A key that works and one that does not |

The speech tests check that audio came back, and for WAV that it is a WAV
file. They do not judge how it sounds, and the transcription tests do not
measure accuracy.

Still open:

- The run of [scripts/e2e](../../scripts/e2e/README.md) through a gateway in
  front of Gnani is reported as passed on 2026-12-24 by the owner; its output
  was not kept. Its part for streamed speech, `--stream`, is not reported yet.

## Run the live tests

The live tests need a key in the environment variable `GNANI_API_KEY`. They
are skipped by default and never run in CI.

```sh
cargo test -p speakmux-providers --lib gnani::live -- --ignored --test-threads=1
```

Each call waits 1.1 seconds after the one before, for Gnani's limit of one
request a second. One run opens 4 live sessions, the English and the Hindi
clip on `prisma-v3.0`, the Hindi one without its language, and the English
and the Gujarati clip on `prisma-v2.5`, and makes 62 requests: 14 for speech to text (the
English, Hindi and Gujarati clips, a prompt, both models, a clip over 30
seconds, two errors and the two key tests) and 48 for speech (34 of them
speak with each voice of `timbre-v3.0`, and five are of streamed speech). At
Gnani's prices it costs about four rupees of the signup credit. With
`--nocapture`, `live_tts_stream` prints when the first and the last sound
came.

`live_tts_cloned_voice` makes a voice only when `SPEAKMUX_CLONE_SAMPLE` names a WAV or MP3 file of 5 to 30
seconds, and does nothing otherwise. Use a recording of yourself. It makes seven more requests, and saves nothing:

```sh
SPEAKMUX_CLONE_SAMPLE=me.wav cargo test -p speakmux-providers --lib live_tts_cloned_voice -- --ignored --nocapture
```

Set `SPEAKMUX_RECORD=1` to save the answers under
`crates/speakmux-providers/src/gnani/recordings/`, with those of the Hindi
and Gujarati clips in `hi/` and `gu/` and those of the older models in
`older/`; any other value saves nothing. Before an answer is saved, its
`request_id`, and in streamed speech every field that holds an id, is replaced with zeros, and the recording's note says so. An
answer that cannot be cleaned with certainty, or that still holds a UUID, is
not saved and fails the test. A test checks every saved recording the same
way on every run.

The rate-limit answer, `error_quota`, is not provoked. It is built from
Gnani's documented 429 and says so in its note. It is written by the same
command with `SPEAKMUX_RECORD=1`.

`gnani::live::sessions` in place of `gnani::live` runs the live sessions
alone. With recording on, the first is saved as `stt_live.frames.jsonl`, and
every id in it is replaced with zeros. With `--nocapture` each prints what was
sent and came when, by the type of each message and never its words.

Read every file under `recordings/` before you commit it.

## Terms

Use of Gnani is subject to its
[terms](https://www.gnani.ai/legal/eula) (its end-user licence, linked from its site's footer). speakmux is self-hosted and
bring-your-own-key only: each user calls Gnani with their own key, under
their own account. See
[decision record 0003](../adr/0003-bring-your-own-key.md).
