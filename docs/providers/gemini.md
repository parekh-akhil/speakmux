# Gemini API

The [Gemini API](https://ai.google.dev) turns speech into text with `gemini-3.5-transcribe` and text into speech
with two Gemini speech models. It has a free tier.

| | |
| --- | --- |
| Speech to text | `gemini-3.5-transcribe`, in 77 languages by Google's list, with word times |
| Live transcription | `gemini-transcribe-live-1`, with words that show while someone is still speaking |
| Text to speech | `gemini-3.8-flash-tts` in 125 languages and `gemini-3.8-flash-lite-tts` in 98, by Google's list, with 30 voices and instructions for the delivery, as WAV or PCM |
| Cost | Nothing on the free tier, within its limits. See [Models](#models) for the paid tier |
| Good to know | Google may use what you send [on the free tier](#free-tier-and-your-data) to improve its products. There are no segments and no speaking speed |

## Get a key

1. Sign in to [Google AI Studio](https://aistudio.google.com) with a Google
   account.
2. Create an API key there. A key on a project without billing uses the free
   tier; see [Free tier and your data](#free-tier-and-your-data).
3. Give the key to speakmux as the credential of the entry:

   ```toml
   [providers.gemini]
   credentials = ["env:GEMINI_API_KEY"]
   ```

   It is sent in the `x-goog-api-key` header, never in the URL.

`speakmux provider add gemini` does step 3 for you: it asks for the key, tests it at no cost and saves it. Then
try it. Both commands count against the limits of your key, or are paid:

```sh
speakmux say "Hello from speakmux." --out hello.wav --model gemini/gemini-3.8-flash-tts --voice Kore
speakmux transcribe hello.wav --model gemini/gemini-3.5-transcribe
```

An app names the same models, or a route that has them. The base URL is
`https://generativelanguage.googleapis.com/v1beta`. It is fixed: an entry of the kind `gemini` refuses a
`base_url`.

Every request speakmux sends sets `"store": false`, so Google is not asked to
keep the request and its answer for later turns. Google's API reference does
not state the default, so speakmux always sends it.

## Free tier and your data

Google's [pricing page](https://ai.google.dev/gemini-api/docs/pricing), read
on 2026-12-18, says of the free tier that what is sent is "Used to improve our
products", and of the paid tier that it is not. On the free tier, the audio
you transcribe and the text you have spoken may be read and used by Google.
Do not send anything on a free key that you would not have Google keep and
use. To keep it out of Google's improvements, use a key on a project with
billing, under Google's paid terms.

The manifest marks each Gemini model with the group `free` and the badge
`Free tier`, so a client can see which models these are.

## Models

Limits were read from Google's pages on 2026-12-18. They were not measured.

| Model | Kind | Limit |
| --- | --- | --- |
| `gemini-3.5-transcribe` | Speech to text | 20 MB per request; one hour of audio, 30 minutes with word timings |
| `gemini-transcribe-live-1` | Live transcription | 10 minutes a session |
| `gemini-3.8-flash-tts` | Text to speech | No limit on the text stated |
| `gemini-3.8-flash-lite-tts` | Text to speech | No limit on the text stated |

The paid tier's prices, in dollars per million tokens, are from Google's
[pricing page](https://aistudio.google.com/docs/pricing), read on 2026-12-21:

| Model | Read | Written | From 2027-01-01 |
| --- | --- | --- | --- |
| `gemini-3.5-transcribe` | $2.00, audio | $12.00, text | No change listed |
| `gemini-3.8-flash-tts` | $0.50, text | $9.00, audio | $1.00 and $18.00 |
| `gemini-3.8-flash-lite-tts` | $0.50, text | $6.00, audio | $1.00 and $12.00 |

`gemini-transcribe-live-1` costs $2.50 per million tokens of audio and $15.00 per million tokens of
text, on the page of
[the model](https://aistudio.google.com/docs/models/gemini-transcribe-live-1), read on 2026-12-24. The
same page puts both together at about $0.38 an hour, and the estimate of a session uses that figure.

The free tier costs nothing. The gateway's estimates use these prices, so they
are too high for a key on the free tier. Check the pricing page before you move
a key to a paid project.

Google's audio page gives 20 MB per request, and its file input page 100 MB
per payload. speakmux takes the smaller. A clip goes in the JSON body in
base64, which makes it a third larger, so the manifest's `max_bytes` for
`gemini-3.5-transcribe` is 14,900,000 bytes of audio: 20 MB less a quarter,
less room for the JSON around it. A longer clip is refused with
`input_too_large` before anything is sent.

The transcription model's languages are the codes of Google's
[transcription page](https://ai.google.dev/gemini-api/docs/transcribe), which
are region tags such as `hi-IN` and `gu-IN`. The gateway checks a request's
language against them by its first part, so `hi` passes for `hi-IN`. Three of
Google's tags start otherwise than the code a client is likely to send:
Mandarin is `cmn-Hans-CN` and Cantonese `yue-Hant-HK`, so `zh` is refused, and
Norwegian is `nb-NO`, so `no` is refused; each with `unsupported_language`,
and a chain moves on to its next target. For these languages send Google's
own tag, such as `cmn-Hans-CN`, or no language, and Gemini finds it. No live
call has checked other forms of these codes, so the manifest does not list
them.

The speech models' languages are those of Google's
[speech page](https://ai.google.dev/gemini-api/docs/speech-generation), which
gives names only; the manifest writes each as its ISO 639 code. Hindi,
Gujarati and English are on all three. The lite speech model lacks 29 of the
languages of the other; the manifest lists both.

## Speech to text

A clip is sent in one request, inline in the body in base64, with its media
type:

```json
{"model": "gemini-3.5-transcribe", "store": false,
 "input": [{"type": "audio", "data": "<base64>", "mime_type": "audio/wav"}],
 "generation_config": {"transcription_config": {"language_codes": ["hi"]}}}
```

The clip is written into the body once, without a second copy of it.
`generation_config` is sent only when there is a language, a prompt or a
request for word timings.

Google's transcription page shows the Files API only, and advises it for
anything longer than a few seconds; its API reference and audio page allow
audio inline. speakmux sends it inline, in one call, and the transcription
model took it in the live run of 2026-12-20.

A clip of raw 16-bit PCM is refused with `unsupported_format` before anything
is sent, because Gemini would need its rate in the request. Send WAV, MP3,
FLAC, Ogg, Opus, WebM or MPEG-4 audio.

What the answer gives:

| Field | From Google's answer |
| --- | --- |
| Text | The text parts of the steps of the type `model_output`, joined |
| Words, with times | The `word_info` annotations of those parts, only when words are asked for |
| Language | The language that was sent; Google returns none |
| Confidence, segments, duration | None: Google documents none of them |

An answer whose status is not `completed` is a `provider_error`. So is an
answer that cannot be read, has no status, or has no text part at all: an
empty transcript is never returned in its place. An answer whose text parts
hold empty text, as a clip of silence may give, is a success with empty text.
Google documents neither for silence; see
[What the live run settled](#what-the-live-run-settled).

### Language

The language of a request is sent as it is, in `language_codes`. The gateway
works with bare codes such as `hi`, and Google's page lists region tags such
as `hi-IN`; Google took the bare codes `en`, `hi` and `gu` in the live run
(see [Which form Google takes](#which-form-google-takes)). With no language,
nothing is sent and Gemini finds it.

### Prompt

Gemini takes no free-text prompt. It takes a custom vocabulary: words it
should expect, such as names. speakmux splits the prompt at commas and line
ends, trims each part, drops empty ones, and sends the parts as
`custom_vocabulary`. The prompt `Priya Deshmukh, Ahmedabad` becomes two
terms. Google takes up to 1,000 terms and advises about 100; its page states
no limit on a term's length and does not say what it answers to more terms.
speakmux does not count the terms: a longer list goes to Google as it is. If
Google refuses it with a 400, a client gets `invalid_request`, which ends the
request: a chain does not fall back on it.

Google says a custom vocabulary cannot be combined with word timings. A
request with both a prompt and word timings is refused with
`unsupported_capability` before anything is sent.

### Word timings and segments

Word timings are asked for inside `mode`, as Google's transcription page
shows:

```json
"transcription_config": {"mode": {"type": "verbatim", "timestamp_granularities": ["word"]}}
```

Google's API reference puts `timestamp_granularities` beside `mode`
instead. Each word comes from a `word_info` annotation, its times from
`start_offset` and `end_offset` (such as `"0.100s"`).

Gemini has no segments. A request for segments (`verbose_json` with
`segment` or with no granularity), alone or together with `word`, is refused
with `unsupported_capability` before anything is sent, and a chain moves on
to its next target. With Gemini as the only or last target, the client gets
that error. [KNOWN_ISSUES.md](../../KNOWN_ISSUES.md) says what a fix would
need.

## Live transcription

A [live transcription](../api.md#get-v1realtime) uses a model of its own,
`gemini-transcribe-live-1`, over a WebSocket of Google's Live API. The two
speech-to-text models do not stand in for each other: a clip sent to the live
model, or a live session with `gemini-3.5-transcribe`, is refused with
`unsupported_capability` before anything is sent, and a chain moves on.

It is built from Google's
[live transcription guide](https://ai.google.dev/gemini-api/docs/live-api/live-transcribe)
and its [Live API reference](https://ai.google.dev/api/live), read on
2026-12-24. The copy of the guide served that day shows the older model it
replaces. No run of it through the gateway is recorded yet; see
[How it was tested](#how-it-was-tested).

| speakmux | Google |
| --- | --- |
| The key | The header `x-goog-api-key`, never the address. The guide puts it in the address; Google's own SDK for Python sends the header |
| The audio | 16-bit PCM in base64, at 8000 or 16000 Hz. Another rate is brought to 16000 |
| `language` | `languageCodes`; without one Google finds the language, but does not say which |
| `prompt`, `keywords` | `customVocabulary`, as for a clip |
| `turn_detection` with a silence | `silenceDurationMs` with that silence |
| `turn_detection: null` | Google's own detection is off; `activityStart` goes before the audio and `activityEnd` with each commit |
| `input_audio_buffer.commit` | `activityEnd`, or `audioStreamEnd` when Google finds the phrases. When nothing was left to say, the phrase is complete after 1.5 seconds |
| Words that may change | `interimInputTranscription` |
| Settled words | `inputTranscription` |

Google gives no times of words and no time at which a phrase began. A session
ends after 10 minutes. In its last minute speakmux
[goes on in a new one](../routing.md#live-transcription). A session that is sent speech and
answers nothing for `idle_timeout_ms` counts as broken, and the chain is asked again; reports in
Google's forum say that sessions of the older model did fall silent.

## Text to speech

Speech is asked for with the text as the user's turn:

```json
{"model": "gemini-3.8-flash-tts", "store": false,
 "input": [{"type": "user_input", "content": [{"type": "text", "text": "..."}]}],
 "response_format": {"type": "audio", "mime_type": "audio/wav"},
 "generation_config": {"speech_config": [{"voice": "Kore"}]}}
```

The audio is the base64 of the last audio part of the answer. The field
`speech_config` is the one of Google's speech page; its API reference names
it `structured_speech_config`.

### Voices

The voice list is fixed in code, from Google's speech page, read on
2026-12-18. It has the 30 prebuilt voices, the same for both speech models:
Zephyr, Puck, Charon, Kore, Fenrir, Leda, Orus, Aoede, Callirrhoe, Autonoe,
Enceladus, Iapetus, Umbriel, Algieba, Despina, Erinome, Algenib, Rasalgethi,
Laomedeia, Achernar, Alnilam, Schedar, Gacrux, Pulcherrima, Achird,
Zubenelgenubi, Sadachbia, Sadaltager, Sulafat and Vindemiatrix. A voice's id
is its name.

A voice carries no language: each speaks every language of its model.
`GET /v1/audio/voices?model=<entry>/gemini-3.8-flash-tts` lists them. A voice
that is not in the list is refused with `unsupported_capability` and nothing
is sent; a chain moves on to its next target. For any other model the list is
empty and the voice is passed on as it is.

### Language and instructions

The model finds the language from the text, so the language of a request is
not sent. The answer names it in `X-Speakmux-Ignored` (see the
[API](../api.md)). Google's speech page lists Hindi, Gujarati and English
for both models; the live tests speak a sentence in each.

Instructions are sent as the style of the text, a `speech_metadata`
annotation:

```json
{"type": "text", "text": "...", "annotations": [{"type": "speech_metadata", "style": "cheerful and friendly"}]}
```

Google means the style for a short description of the delivery, such as
"whispered urgently", and not for the speaker's age, gender or accent. Blank
instructions are not sent.

### Output format

| Format | Sent to Google |
| --- | --- |
| WAV | `audio/wav` (Google gives 24000 Hz, mono, 16-bit) |
| PCM, 16-bit | `audio/l16` with `sample_rate` |

PCM is sent only at 8000, 16000 or 24000 Hz, the rates Google's speech page
shows; any other rate is refused with `unsupported_format`. MP3, Opus, FLAC,
Ogg Vorbis, WebM and MPEG-4 audio are refused with `unsupported_capability`.
In each case nothing is sent.

The answer must be the audio asked for: an answer with no audio, audio that
is not base64 or is empty, a WAV answer that is not a WAV file and a PCM
answer that is one are each an answer that cannot be used, and a client gets
`provider_error`.

### Streamed speech

For [streamed speech](../api.md#streamed-speech) the body has `"stream": true`
and the answer is events. The audio is in the `step.delta` events whose
`delta` has the type `audio`, in base64, and speakmux passes each part on as
it arrives (`X-Speakmux-Streamed: provider`). `interaction.completed` ends the
speech and holds the tokens. An `error` event, an interaction that did not
complete, or an answer that ends before it did is a failure.

Both formats are asked for as `audio/l16`, WAV at 24000 Hz, and speakmux
writes the header of the WAV file. Speech is streamed at 24000 Hz only: Google
refused 16000 Hz with a 400 in the live run of 2026-12-24, though its page
names that rate. So PCM at another rate is refused with `unsupported_format`
before anything is sent, and so is audio that says it has another rate.

The events are those of Google's
[streaming guide](https://ai.google.dev/gemini-api/docs/interactions/streaming)
and API reference, read on 2026-12-24. Neither shows an event with audio as it
is sent; in the live run of that day each `step.delta` held `audio/l16` with
its `sample_rate`. No run of streamed speech through the gateway is recorded
yet; see [How it was tested](#how-it-was-tested).

### Speaking speed

Gemini has no speaking speed. A speed of exactly 1.0 is not sent; any other
speed is refused with `unsupported_capability` before anything is sent.

### Long text

Google states no limit on the text, so the manifest sets no `max_chars` and
the gateway does not split it. A 413 from Google is reported as
`input_too_large`.

## Errors and rate limits

Google's [errors page](https://ai.google.dev/gemini-api/docs/api-errors) gives
the Interactions endpoint's errors as `{"error": {"code": "<code>",
"message": "..."}}`. The older `generateContent` endpoint answers a wrong key
with status 400 and the reason `API_KEY_INVALID`. A call made on 2026-12-19
with a key that does not exist got that older form from the Interactions
endpoint too, inside a JSON array of one element; speakmux reads both. speakmux
maps errors by status:

| Status | Google's meaning | speakmux reports |
| --- | --- | --- |
| 401, 403, and a 400 naming `API_KEY_INVALID` | Key missing, wrong or without permission | `provider_auth` |
| 402, 429, and a 400 `failed_precondition` | Payment required, rate limit or quota; free tier not offered where you are, or billing needed | `provider_quota` |
| 413 | Request too large | `input_too_large` |
| Any other 400, 404, 422 | Bad request, unknown field or model | `invalid_request` |
| Any other | Server errors and the rest | `provider_error` |

Google answers 400 `failed_precondition` when the free tier is not offered in
the caller's region or the project needs billing. That is about the account
behind the key, not the request, so speakmux reports it as it does a 402: the
key is set aside for a while and a chain moves on to its next target. Any
other 400 is `invalid_request`, which ends the request.

A client gets the code and a fixed message, never Google's text. The log has
Google's message, with the key removed, only with
[`log_provider_messages = true`](../configuration.md#server) in `[server]`.

Google documents no `retry-after` header and advises waiting with growing
pauses. When one is sent, speakmux passes its wait on.

## Not supported

- The Files API, Vertex AI, the older `generateContent` endpoint, and the Live
  API for anything but transcription. A Vertex AI key or a service account does not work here.
- Segments, diarization, a detected language and confidence for speech to
  text. A request for segments is refused, also when it asks for words.
- Raw PCM clips for speech to text, and any format but WAV and PCM for
  speech. Mu-law and A-law, which Google can return, are not asked for.
- A speaking speed, several speakers in one request, and voices beyond the 30
  prebuilt ones.

## How it was tested

Google's API is not in the OpenAI audio format, so speakmux reaches it through an adapter of its own, the kind
`gemini`. Both sides use one endpoint, `POST /v1beta/interactions`, with a JSON body. The adapter is built from
Google's documentation, read on 2026-12-18, and was checked against Google itself:

| What | When | Through the gateway |
| --- | --- | --- |
| Speech to text and text to speech | The 13 live tests passed on 2026-12-20 | The OpenAI Python SDK passed 16 checks the same day |
| Live transcription | The live tests passed on 2026-12-24 | Still to come |
| Streamed speech | The live test passed on both speech models on 2026-12-24 | Still to come |

The test suite replays what these runs saved. [PROVIDERS.md](../../PROVIDERS.md) gives the status of each
capability.

## Which form Google takes

Google's guide pages and its API reference disagree in three places. speakmux
follows the guide pages, and each choice is one field in the adapter. The live
run of 2026-12-20 showed that Google takes speakmux's form of all three:

| What | speakmux sends (guide page) | The other form |
| --- | --- | --- |
| Word timings | `timestamp_granularities` inside `mode` | Beside `mode` (API reference) |
| The voice | `generation_config.speech_config` | `structured_speech_config` (API reference) |
| The language | The bare code, such as `hi` | The region tag, such as `hi-IN` (transcription page) |

Three live tests, `gemini::live::forms`, send both forms of each and print
what Google made of them. Each fails when speakmux's form is not taken, and
says whether the other one was; all three passed.

## Run the live tests

The live tests need a key in the environment variable `GEMINI_API_KEY`.
They are skipped by default and never run in CI.

```sh
cargo test -p speakmux-providers --lib gemini::live -- --ignored --test-threads=1 --nocapture
```

One run makes 40 requests and opens 3 live sessions:

- Speech to text, 8: the English, Hindi and Gujarati weather clips plain and
  with their language, `en-names.wav` with the prompt `Deshmukh`, and
  `en-long.wav` with word timings.
- Speech, 24: one sentence, then an English, a Hindi and a Gujarati sentence
  on both speech models in WAV and in PCM, one sentence in the voice
  Vindemiatrix, and streamed speech: the same sentences on both models, and a
  text of 224 characters on each in WAV and in PCM. `--nocapture` shows when
  its first and last sound came.
- Live transcription, 3 sessions: the English clip with its language, the
  Hindi one without and the Gujarati one with it, 13 seconds of audio at the
  speed of speech. `gemini::live::sessions` runs these alone; with
  `SPEAKMUX_RECORD=1` the first is saved as `stt_live.frames.jsonl`.
- Errors, 2: a key Google does not know and a model it does not have.
- The forms of [Which form Google takes](#which-form-google-takes), 6.
  `--nocapture` shows what they print.

Run them seldom: every request counts against the key's rate limits. A 429
fails the test that got it, and the test can be run again later. To run only the form tests, use
`gemini::live::forms` in place of `gemini::live`.

Set `SPEAKMUX_RECORD=1` to save the answers under
`crates/speakmux-providers/src/gemini/recordings/`, with those of the Hindi
and Gujarati clips and sentences in `hi/` and `gu/`, and those of the lite
speech model in `lite/`; any other value saves nothing. The form tests save
nothing. Before an answer is saved, the ids of the call are replaced with
zeros after their start: the interaction's `id` (after `interactions/`) and
the `id` of each step (after `step_`). In streamed speech every field that
holds an id is replaced, whole. The recording's note names what was
replaced. An answer is not saved, and fails the test, when it cannot be
cleaned with certainty or still holds another interaction id, a project
number or what starts as a Google API key. The base64 audio of a speech
answer is decoded and its WAV notes are searched the same way; the samples
are not. A test checks every saved recording the same way on every run.

### What the live run settled

Besides [which form Google takes](#which-form-google-takes), the live run of
2026-12-20 showed what the documentation leaves open:

- The transcription model takes audio inline, as speakmux sends it.
- A key Google does not know gets the older 400 naming `API_KEY_INVALID`,
  inside a JSON array of one element; speakmux reads it as `provider_auth`, as
  it would 401 `authentication`. A model Google does not have gets 404.
- The bare language codes `en`, `hi` and `gu` are taken, and each clip comes
  back in its own script.

Two things are still open:

- What a clip of silence gives. An answer with a text part whose text is
  empty is an empty transcript; an answer with no text part at all is
  `provider_error`. If Google answers silence with no text part, the adapter
  has to change.
- An answer that names a project number (`projects/` and digits), such as a
  detail of an error, cannot be saved as a recording: the scrubber refuses
  it, saves nothing, and the test that got it fails. The failure names the
  recording and the reason, never the answer, so such an answer has to be
  read by hand, by making that request again outside the tests, before the
  scrubber is taught to clean it. None came up on 2026-12-20.

The free tier allows few speech requests a day, so a second run on the same
day can fail its speech tests with 429. That is the rate limit, not a fault.

The rate-limit answer, `error_quota`, is not provoked. It is built from the
error shape and the code `rate_limit_exceeded` of Google's errors page, with
a message written for it, and says so in its note. It is written by the same
command with `SPEAKMUX_RECORD=1`.

A speech answer is base64 WAV inside JSON, about a third larger than the
audio; the sentences are kept short for that reason. Read every file under
`recordings/` before you commit it.

## Terms

Use of the Gemini API is subject to Google's
[terms](https://ai.google.dev/gemini-api/terms). speakmux is self-hosted and
bring-your-own-key only: each user calls Google with their own key, under
their own account and its terms. See
[decision record 0003](../adr/0003-bring-your-own-key.md).
