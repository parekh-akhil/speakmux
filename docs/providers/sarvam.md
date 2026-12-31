# Sarvam

[Sarvam](https://www.sarvam.ai) turns speech into text with Saaras, in 23 Indian languages, and text into speech
with Bulbul, in eleven.

> **Built, not tried with Sarvam yet.** The adapter is written from Sarvam's documentation and tested with answers
> written by hand. No request has reached Sarvam. [How it was tested](#how-it-was-tested) says what is missing.

| | |
| --- | --- |
| Speech to text | `saaras:v4` and `saaras:v3`, for clips of at most 30 seconds |
| Live transcription | Not built. Sarvam has it |
| Text to speech | `bulbul:v4-flash` with 222 voices and `bulbul:v3` with 37, as WAV, PCM, MP3, Opus or FLAC |
| Languages | Speech: Bengali, English, Gujarati, Hindi, Kannada, Malayalam, Marathi, Odia, Punjabi, Tamil and Telugu. Transcription: these and [twelve more](#models) |
| Cost | ₹29.40 an hour of audio; ₹20 for 10,000 characters of speech with `bulbul:v4-flash`, ₹30 with `bulbul:v3`. A new account gets ₹100. See [Models](#models) |
| Good to know | A clip over 30 seconds that is not WAV [does not move on](../../KNOWN_ISSUES.md#sarvam-takes-clips-of-at-most-30-seconds) to the next provider of a route |

## Get a key

1. Sign in to Sarvam's dashboard at <https://dashboard.sarvam.ai>. Sarvam's
   pricing page, read on 2026-12-31, says a new account gets ₹100 of credit
   that does not expire.
2. Create an API key in the dashboard.
3. Give the key to speakmux as the credential of the entry:

   ```toml
   [providers.sarvam]
   credentials = ["env:SARVAM_API_KEY"]
   ```

   It is sent in the header `api-subscription-key`, never in the URL.

`speakmux provider add sarvam` does step 3 for you: it asks for the key, tests it at no cost and saves it. Then
try it. Both commands are paid calls:

```sh
speakmux say "Hello from speakmux." --out hello.wav --model sarvam/bulbul:v4-flash --voice shubh_enhi_ads
speakmux transcribe hello.wav --model sarvam/saaras:v4
```

An app names the same models, or a route that has them. The base URL is `https://api.sarvam.ai`. It is fixed:
an entry of the kind `sarvam` refuses a `base_url`.

## Models

Prices are those of the pay-as-you-go plan on Sarvam's
[pricing page](https://www.sarvam.ai/api-pricing), read on 2026-12-31. The page
does not say whether tax is in them, and they were not measured.

| Model | Kind | Price | Limit |
| --- | --- | --- | --- |
| `saaras:v4` | Speech to text | ₹0.49 a minute | 30 seconds a clip |
| `saaras:v3` | Speech to text | ₹0.49 a minute | 30 seconds a clip |
| `bulbul:v4-flash` | Text to speech | ₹2 per 1,000 characters | 2,500 characters a request |
| `bulbul:v3` | Text to speech | ₹3 per 1,000 characters | 2,500 characters a request |

The prices are in rupees. The usage log turns them into dollars at
`inr_per_usd` of [`[usage]`](../configuration.md#usage), 92.37 unless you set
it, and keeps the rate with each estimate.

The speech models speak Bengali, English, Gujarati, Hindi, Kannada, Malayalam,
Marathi, Odia, Punjabi, Tamil and Telugu. The transcription models take these
and Assamese, Bodo, Dogri, Kashmiri, Konkani, Maithili, Manipuri, Nepali,
Sanskrit, Santali, Sindhi and Urdu.

A request may name a language without its region: speakmux sends `hi` as
`hi-IN`, and any other region as `IN`, the only one Sarvam has. Odia is `or`
in a request and in an answer, and goes to Sarvam as `od-IN`, its own code.

## Speech to text

A clip is sent in one multipart request, `POST /speech-to-text`, as `file`,
with `model`, `language_code` and `mode=transcribe`, which keeps the language
that was spoken. WAV, MP3, FLAC, Ogg, Opus, MPEG-4 and WebM audio are sent as
they are. Raw PCM is refused with `unsupported_format` before anything is
sent.

A request with no language sends `unknown`, and Sarvam finds it.

A clip may be at most 30 seconds long. The gateway refuses a longer WAV clip
before it calls Sarvam, and a chain moves on to its next target. For another
format the gateway cannot tell the length, so the clip is sent. Sarvam answers
every bad request with the same code, so its refusal is `invalid_request`, and
a chain stops there.

What the answer gives:

| Field | From Sarvam's answer |
| --- | --- |
| Text | `transcript` |
| Language | `language_code`, else the language that was sent |
| Words | `words`, on `saaras:v4`. A word Sarvam could not time is left out; the text has it |
| Segments | `segments`. Sarvam says there is usually one for the whole clip |
| Duration | Measured by speakmux for a WAV clip, and only when times were asked for |

Sarvam gives words or segments, not both in one request, so a request for both
is refused with `unsupported_capability` before anything is sent, and a chain
moves on. It gives no confidence in the words.

`saaras:v3` takes no prompt and times no words. A request for either is
refused with `unsupported_capability` before anything is sent.

### Prompt

Saaras takes no free-text prompt. `saaras:v4` takes key terms: words it should
expect, such as names. speakmux splits the prompt at commas and line ends,
trims each part, drops empty ones and sends the terms as `keyterms`. Sarvam
takes up to 50 terms of up to 64 characters each. More, or longer ones, go to
Sarvam, whose refusal is `invalid_request`.

## Text to speech

Speech is asked for with `POST /text-to-speech`, the text, model, voice,
language and audio settings as JSON. The answer holds the audio in base64.

Sarvam needs a language. When a request names none, speakmux finds it from the
script of the text and sends that, and English for Latin letters. Marathi and
Hindi share a script, so name the language for Marathi.

### Voices

The voice list is fixed in code, from Sarvam's Python library, `sarvamai`
0.1.52. `GET /v1/audio/voices?model=<entry>/<model>` lists it, and Sarvam's
[voices page](https://docs.sarvam.ai/api/api-guides-tutorials/text-to-speech/voices)
describes them.

- `bulbul:v4-flash` has 222 voices, named `<name>_<language>_<style>`, such as
  `shubh_hi_ads`; `enhi` is a voice for English and Hindi. The list gives the
  languages in the name. No voice is named for Malayalam or Odia.
- `bulbul:v3` has 37 voices, and each speaks all eleven languages. The first
  is `shubh`, Sarvam's default.

The two models share no voice. A voice that is not in its model's list is
refused with `unsupported_capability` and nothing is sent. For a model not in
the manifest the voice is passed on as it is.

Instructions are not sent. The answer names them in `X-Speakmux-Ignored` (see
the [API](../api.md)).

### Output format

| Format | Sent to Sarvam |
| --- | --- |
| WAV | `output_audio_codec=wav`, 24000 Hz |
| PCM, 16-bit | `output_audio_codec=linear16`, at the rate asked for |
| MP3 | `output_audio_codec=mp3`, 24000 Hz |
| Opus | `output_audio_codec=opus`, 24000 Hz |
| FLAC | `output_audio_codec=flac`, 24000 Hz |

PCM is sent only at 8000, 16000, 22050, 24000, 32000, 44100 or 48000 Hz; any
other rate is refused with `unsupported_format`. Ogg Vorbis, WebM and MPEG-4
audio are refused with `unsupported_capability`. In each case nothing is sent.

### Streamed speech

For [streamed speech](../api.md#streamed-speech) the same body goes to
`POST /text-to-speech/stream`, whose answer is the audio itself. speakmux
passes each part on as it arrives (`X-Speakmux-Streamed: provider`). Sarvam
streams at 24000 Hz at most, so PCM at a higher rate is asked for as a whole
answer.

### Speaking speed

A speed from 0.5 to 2.0 is sent as `pace`. A speed of exactly 1.0 is not sent.
Any other speed is refused with `unsupported_capability` before anything is
sent.

### Long text

Sarvam takes at most 2,500 characters a request. The gateway splits longer
text into pieces within that limit and joins their audio; `[chunking]` in the
[configuration](../configuration.md#chunking) holds its settings.

## Errors

speakmux maps Sarvam's errors by status:

| Status | Sarvam's meaning | speakmux reports |
| --- | --- | --- |
| 401, 403 | Key missing or wrong | `provider_auth` |
| 402, 429 | Out of credit, or too many requests | `provider_quota` |
| 413 | Request too large | `input_too_large` |
| 400, 404, 422 | Bad request | `invalid_request` |
| Any other | Sarvam's own failure | `provider_error` |

A client gets the code and a fixed message, never Sarvam's text. When a
`retry-after` header is sent, speakmux passes its wait on.

## Test a key

The web page's key test asks for the account's pronunciation dictionaries,
`GET /text-to-speech/pronunciation-dictionary`. That is no speech request, so
it uses no credit by Sarvam's price list. Sarvam lists no speech models, so the
test shows none.

## Not supported

- Live transcription, though Sarvam has it over a WebSocket.
- Sarvam's batch API, its translating and transliterating modes, its
  pronunciation dictionaries and its WebSocket speech.
- Words and segments in one request, and confidence, as above.
- Raw PCM clips, and Ogg Vorbis, WebM and MPEG-4 audio for speech.

[Pass-through](../pass-through.md) reaches the first two endpoints of this page, and with `"all"` every other
path that is not a WebSocket.

## How it was tested

Sarvam's API is not in the OpenAI audio format, so speakmux reaches it through an adapter of its own, the kind
`sarvam`. It is built from Sarvam's documentation at <https://docs.sarvam.ai> and its Python library, read on
2026-12-31.

The tests check each request the adapter sends, and how it reads answers written by hand from that documentation.
**No request has been made to Sarvam itself**, so these are open:

- whether Sarvam takes the requests and answers as its documentation says, for each capability;
- whether every voice of the list works;
- what Sarvam answers for a clip that is too long;
- how good the transcripts and the speech are.

Until the live tests have run, the capabilities they check are `planned` in [PROVIDERS.md](../../PROVIDERS.md).

## Run the live tests

The live tests need a key in the environment variable `SARVAM_API_KEY`. They
are skipped by default and never run in CI.

```sh
cargo test -p speakmux-providers --lib sarvam::live -- --ignored --test-threads=1
```

One run transcribes short English, Hindi and Gujarati clips, speaks short
sentences with both models, in WAV, PCM, MP3 and Opus, whole and streamed, and
with one voice for each language of `bulbul:v4-flash`, and provokes two
errors. At Sarvam's prices it costs about three rupees of the signup credit.

Set `SPEAKMUX_RECORD=1` to save the answers under
`crates/speakmux-providers/src/sarvam/recordings/`; any other value saves
nothing. Before an answer is saved, its `request_id` is replaced with zeros,
and the recording's note says so. An answer that cannot be cleaned with
certainty is not saved and fails the test. Read every file under `recordings/`
before you commit it.

## Terms

Use of Sarvam is subject to its [terms](https://www.sarvam.ai/terms-of-service), read on 2026-12-31. They forbid
sharing a key and giving others access to the API, and they say Sarvam may use what you send and what it answers
to train its models, as its privacy policy describes. speakmux is self-hosted and bring-your-own-key only: each
user calls Sarvam with their own key, under their own account. See
[decision record 0003](../adr/0003-bring-your-own-key.md).
