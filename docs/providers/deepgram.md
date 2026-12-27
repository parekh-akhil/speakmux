# Deepgram

[Deepgram](https://deepgram.com) turns speech into text with Nova-3 and text into speech with Aura-2.

| | |
| --- | --- |
| Speech to text | `nova-3`, in 99 languages by Deepgram's list, with word times, segments and confidence |
| Live transcription | `nova-3`, with words that show while someone is still speaking |
| Text to speech | `aura-2`, with 90 voices in 7 languages, as WAV, PCM, MP3, Opus or FLAC |
| Cost | $0.258 an hour of audio and $0.030 for 1,000 characters of speech; a new account gets a $200 credit. See [Models](#models) |
| Good to know | Name the language of a Gujarati clip: Deepgram [does not detect it](#without-a-language) |

## Get a key

1. Create an account at <https://console.deepgram.com>. Deepgram's pricing
   page, read on 2026-12-18, says a new account gets a $200 credit, with no
   card and no expiry.
2. Create an API key in the console.
3. Give the key to speakmux as the credential of the entry:

   ```toml
   [providers.deepgram]
   credentials = ["env:DEEPGRAM_API_KEY"]
   ```

   It is sent as `Authorization: Token <key>`, never in the URL.

`speakmux provider add deepgram` does step 3 for you: it asks for the key, tests it at no cost and saves it. Then
try it. Both commands are paid calls:

```sh
speakmux say "Hello from speakmux." --out hello.wav --model deepgram/aura-2 --voice thalia-en
speakmux transcribe hello.wav --model deepgram/nova-3
```

An app names the same models, `deepgram/aura-2` and `deepgram/nova-3`, or a route that has them. The base URL is
`https://api.deepgram.com/v1`. It is fixed: an entry of the kind `deepgram` refuses a `base_url`.

## Models

Limits were read from Deepgram's pages on 2026-12-18, the price of Nova-3 on
2026-12-21 and that of Aura-2 on 2026-12-20. They were not measured. Check
Deepgram's pages for current values.

| Model | Kind | Price | Limit |
| --- | --- | --- | --- |
| `nova-3` | Speech to text | $0.0043 a minute, $0.258 an hour | 2 GB per request; 10 minutes of processing |
| `aura-2` | Text to speech | $0.030 per 1,000 characters | 2,000 characters per request |

The Nova-3 price is for pre-recorded audio in one language, which is what
speakmux sends for a clip. [Live transcription](#live-transcription) costs $0.0048 a minute with a
language and $0.0058 without one (pricing page, 2026-12-23). Keyterm prompting costs
$0.0013 a minute more; see [Prompt](#prompt). Smart formatting, which speakmux
always asks for, costs nothing extra.

Nova-3's languages are those of Deepgram's
[models and languages page](https://developers.deepgram.com/docs/models-languages-overview),
Hindi and Gujarati among them. The manifest lists them.

## Speech to text

A clip is sent in one request, `POST /v1/listen`, as the raw body with its
type as `Content-Type` (`audio/wav` for WAV). The options go in the query:
`model`, `smart_format=true`, and those below.

A clip of raw 16-bit PCM is refused with `unsupported_format` before anything
is sent, because Deepgram would need its rate and channels in the query. Send
WAV or another container.

What the answer gives:

| Field | From Deepgram's answer |
| --- | --- |
| Text | `transcript` of the first alternative of the first channel |
| Confidence | `confidence` of that alternative, from 0 to 1 |
| Words, with times | `words` of that alternative, each as its `punctuated_word` when there is one |
| Segments, with times | `results.utterances`, asked for with `utterances=true` only when segments or words are wanted |
| Duration | `metadata.duration` |
| Language | `detected_language` of the channel, else the language that was sent |

An answer with status 200 and no channel, no alternative or no transcript is
an answer that cannot be used: a client gets `provider_error`. A clip of silence, with an empty
transcript, is a success with empty text.

### Without a language

Deepgram assumes English when a request names no language, so a Hindi clip
would come back as English words. speakmux therefore sends
`detect_language=true` when a request names no language, and the answer
gives the language Deepgram found.

Deepgram detects 35 languages; Hindi is one and Gujarati is not
([language detection](https://developers.deepgram.com/docs/language-detection)).
For a language Nova-3 lacks, Deepgram may fall back to an older model. To be
sure of Gujarati, send `language=gu`.

A request with a language sends `language=<code>` and no detection.

### Prompt

Nova-3 takes no free-text prompt. It takes key terms: words it should expect,
such as names. speakmux splits the prompt at commas and line ends, trims each
part, drops empty ones, and sends each as its own `keyterm`. The prompt
`Priya Deshmukh, Ahmedabad` becomes two terms, `Priya Deshmukh` and
`Ahmedabad`. A term of several words stays one term.

**Keyterm prompting is a paid add-on at Deepgram**: a request with a prompt
costs $0.0013 a minute more (pricing page, 2026-12-18). Leave the prompt out
when you do not need it. Deepgram advises 20 to 50 terms, and takes at most
500 tokens across all terms of a request
([keyterm prompting](https://developers.deepgram.com/docs/keyterm)); a
request over that is refused with "Keyterm limit exceeded", and the page
gives no status. speakmux does not count the terms or their tokens: a longer
prompt goes to Deepgram as it is. If Deepgram refuses it with a 400, a client
gets `invalid_request`, which ends the request: a chain does not fall back on
it.

### Live transcription

A [live transcription](../api.md#get-v1realtime) is a WebSocket at `/v1/listen`. It follows
Deepgram's [reference](https://developers.deepgram.com/reference/speech-to-text/listen-streaming), read
on 2026-12-23. No run of it through the gateway is recorded yet; see [How it was tested](#how-it-was-tested).

| speakmux | Deepgram |
| --- | --- |
| The audio | `encoding=linear16`, `channels=1` and `sample_rate`, the rate the app sends |
| `language` | `language`; without one `language=multi`, its model for ten languages. Live audio has no `detect_language`, so name the language when you know it, and always for Gujarati, which `multi` lacks |
| `prompt`, `keywords` | `keyterm`, one for each term, as for a clip |
| `turn_detection` with a silence | `endpointing` with that silence, and `utterance_end_ms` with at least 1,000, for a pause with noise in it |
| `turn_detection: null` | `endpointing=false` |
| `input_audio_buffer.commit` | `Finalize`. When nothing was left to say, Deepgram may not answer; the phrase is then complete after 1.5 seconds |
| Words that may change, and settled ones | `interim_results=true`: `is_final` tells them apart |
| Someone began to speak | `vad_events=true` |
| Nobody sends audio | `KeepAlive` every four seconds, since Deepgram closes a silent session after ten |
| The end | `CloseStream`, after which Deepgram sends the last words |

## Text to speech

Speech is asked for with `POST /v1/speak`, the text as `{"text": ...}`.

### Voices

Deepgram names a voice inside its model: `aura-2-thalia-en`. speakmux keeps
the two apart, as the OpenAI format does: the model is `aura-2` and the voice
is `thalia-en`. The adapter joins them for Deepgram.

The voice list is fixed in code, from Deepgram's
[voices page](https://developers.deepgram.com/docs/tts-models), read on
2026-12-18. It has 90 voices. Each voice speaks one language, which is the
end of its id:

| Language | Voices | First in the list |
| --- | --- | --- |
| English (`en`) | 41 | `amalthea-en` |
| Spanish (`es`) | 17 | `sirio-es` |
| Dutch (`nl`) | 9 | `beatrix-nl` |
| French (`fr`) | 2 | `agathe-fr` |
| German (`de`) | 7 | `elara-de` |
| Italian (`it`) | 9 | `melia-it` |
| Japanese (`ja`) | 5 | `uzume-ja` |

`GET /v1/audio/voices?model=<entry>/aura-2` lists them all, each with its
language. A voice that is not in the list is refused with
`unsupported_capability` and nothing is sent; a chain moves on to its next
target. For a model other than `aura-2` the list is empty and the voice is
passed on as it is.

The language of a request is not sent: the voice decides it. Instructions are
not sent either. The answer names each of them that the client sent in
`X-Speakmux-Ignored` (see the [API](../api.md)).

### Output format

| Format | Sent to Deepgram |
| --- | --- |
| WAV | `encoding=linear16&container=wav` (24000 Hz, Deepgram's default) |
| PCM, 16-bit | `encoding=linear16&container=none&sample_rate=<rate>` |
| MP3 | `encoding=mp3` (22050 Hz) |
| Opus | `encoding=opus` (in an Ogg container, 48000 Hz) |
| FLAC | `encoding=flac` (the live-run script and the test of streamed speech ask for it) |

PCM is sent only at 8000, 16000, 24000, 32000 or 48000 Hz, the rates
Deepgram takes for `linear16`; any other rate is refused with
`unsupported_format`. Ogg Vorbis, WebM and MPEG-4 audio are refused with
`unsupported_capability`. In each case nothing is sent.

The answer must be the audio asked for: a JSON answer, an empty one, a WAV
answer that is not a WAV file and a PCM answer that is one are each an answer
that cannot be used, and a client gets `provider_error`.

### Streamed speech

Deepgram sends the audio of `POST /v1/speak` while it makes it, in every
format of the table, so [streamed speech](../api.md#streamed-speech) is the
same request, and speakmux passes each part on as it arrives
(`X-Speakmux-Streamed: provider`). No run of it through the gateway is recorded
yet; see [How it was tested](#how-it-was-tested).

### Speaking speed

A speed from 0.7 to 1.5 is sent as `speed`. A speed of exactly 1.0 is not
sent. Any other speed is refused with `unsupported_capability` before
anything is sent. Deepgram says speed is not yet supported in every language.

### Long text

Deepgram takes at most 2,000 characters per request. The gateway splits longer text into pieces within that limit
and joins their audio; `[chunking]` in the
[configuration](../configuration.md#chunking) holds its settings. With
chunking off it refuses such text with `input_too_large`. The adapter alone
does not split text or check its length; it reports a 413 from Deepgram as
`input_too_large`.

## `mip_opt_out`

Deepgram's Model Improvement Partnership keeps "fractional increments" of
what is sent to it, to improve its models
([the program's page](https://developers.deepgram.com/docs/the-deepgram-model-improvement-partnership-program)).
A request can opt out with `mip_opt_out=true`, for speech to text and for
speech alike. Deepgram's API reference points to its documentation for the
effect of opting out on the price; the program's page, read on 2026-12-18,
states none.

speakmux does not send `mip_opt_out`, so Deepgram's default applies: the
audio and text you send may be kept for model improvement. A switch for it is
later work. Until then, do not send Deepgram anything you would not have it
keep, or opt out under your own account's agreement with Deepgram.

## Errors and rate limits

Deepgram's errors carry `err_code`, `err_msg` and `request_id`, or, for some,
`category`, `message`, `details` and `request_id`
([errors](https://developers.deepgram.com/docs/errors)). speakmux maps them by
status:

| Status | Deepgram's meaning | speakmux reports |
| --- | --- | --- |
| 401 | Key missing or wrong | `provider_auth` |
| 402, 429 | Out of credit, or too many requests | `provider_quota` |
| 413 | Text or upload too large | `input_too_large` |
| 400, 403, 404 | Bad request, a model the project has no access to or does not exist, unknown project | `invalid_request` |
| 422 and any other | Among them an upload cut short | `provider_error` |

A client gets the code and a fixed message, never Deepgram's text. The log has
Deepgram's message, with the key removed, only with
[`log_provider_messages = true`](../configuration.md#server) in `[server]`.

Deepgram documents no `retry-after` header for a 429 and advises waiting with
growing pauses. When one is sent, speakmux passes its wait on.

## What Deepgram billed

Deepgram gives every request an id: `metadata.request_id` of a transcription,
and the `dg-request-id` header of an answer. speakmux keeps the id with the
request in the usage log, and reads what Deepgram billed for it with
`GET /v1/projects/{project}/requests/{id}`, using the key that made the
request, 2, 10 and 30 minutes after the request ended, until Deepgram has
recorded it. The cost is `response.details.usd` of the answer. Activity and
Usage show it in place of the estimate; see
[decision record 0011](../adr/0011-billed-costs-and-prices.md).

The key needs Deepgram's `usage:read` scope, which the Member role and above
have; a key that may not read usage gets 403, keeps the estimates, and the
Services page says so. `[billing] deepgram = false` turns the reading off; see
[configuration.md](../configuration.md#billing). Deepgram keeps its request log
for 90 days. A text spoken in pieces has one id for each piece, and its bill
is their sum once every piece is billed.

## Not supported

- Speech over a WebSocket, callbacks, diarization and Deepgram's audio intelligence options.
- Models other than Nova-3 and Aura-2 in the manifest. A chain may still name
  another model, such as `nova-2`, without limits from the manifest.
- Raw PCM clips for speech to text, and Ogg Vorbis, WebM and MPEG-4 audio for
  speech.
- `mip_opt_out`, as above.

## How it was tested

Deepgram's API is not in the OpenAI audio format, so speakmux reaches it through an adapter of its own, the kind
`deepgram`. The adapter is built from Deepgram's documentation, read on 2026-12-17 and 2026-12-18, and was
checked against Deepgram itself:

| What | When | Through the gateway |
| --- | --- | --- |
| Speech to text and text to speech | The 16 live tests passed on 2026-12-20 | The OpenAI Python SDK passed 18 checks the same day |
| Live transcription | The live tests passed on 2026-12-24 | Still to come |
| Streamed speech | The live test passed in every format on 2026-12-24 | Still to come |

The test suite replays what these runs saved. [PROVIDERS.md](../../PROVIDERS.md) gives the status of each
capability.

## Run the live tests

The live tests need a key in the environment variable `DEEPGRAM_API_KEY`.
They are skipped by default and never run in CI.

```sh
cargo test -p speakmux-providers --lib deepgram::live -- --ignored --test-threads=1
```

One run opens 3 live sessions, the English clip with its language, the Hindi
one without and the Gujarati one with it, and makes 33 requests: eleven for speech to text, twenty for speech
(seven of them speak with the first voice of each language, and six are of
streamed speech) and two errors, a
key Deepgram does not know and a model it does not have. Two of them,
`live_billed_cost_of_a_transcription` and `live_billed_cost_of_speech`, then
read what Deepgram billed for their request, every 20 seconds for up to ten
minutes, with the key; the key needs `usage:read`. They save nothing.
`live_tts_stream` speaks 224 characters in each of the five formats and, with
`--nocapture`, prints when the first and the last sound came. The prompt test uses key
terms, which cost extra. To run the speech tests alone, use
`deepgram::live::live_tts` in place of `deepgram::live`.

Set `SPEAKMUX_RECORD=1` to save the answers under
`crates/speakmux-providers/src/deepgram/recordings/`, with those of the Hindi
and Gujarati clips in `hi/` and `gu/`; any other value saves nothing. Before
an answer is saved, the ids of the call are replaced with zeros:
`metadata.request_id`, `metadata.sha256`, `metadata.transaction_key` unless it
reads `deprecated`, the `id` of each utterance and the `request_id` of an
error. The recording's note names what was replaced. An answer that cannot be
cleaned with certainty, or that still holds a UUID other than a model's, is
not saved and fails the test. A test checks every saved recording the same
way on every run.

### What the live run settled

The live run of 2026-12-20 showed what Deepgram's documentation leaves open:

- The status of a model Deepgram does not have: a 403, "Project does not have
  access to the requested model". A 403 is therefore `invalid_request`, not
  `provider_auth`: a wrong model name fails that request and leaves the key in
  use for every other model.
- The WAV file of a speech answer is streamed, so its two length fields hold
  a placeholder, `0x7FFF0000` for the samples, not the length. speakmux reads
  such a file to its end.
- FLAC comes back as speakmux asks for it. Only the live-run script checked
  this.

The rate-limit answer, `error_quota`, is not provoked. It is built from
Deepgram's documented 429 and says so in its note. It is written by the same
command with `SPEAKMUX_RECORD=1`.

`deepgram::live::sessions` in place of `deepgram::live` runs the live sessions
alone: 13 seconds of audio at the speed of speech. With recording on, the
first is saved as `stt_live.frames.jsonl`, and every id in it is replaced with
zeros.

Read every file under `recordings/` before you commit it.

## Terms

Use of Deepgram is subject to its [terms](https://deepgram.com/terms). They
forbid reselling Deepgram's services or making them available on a
stand-alone basis (section 2.4, read on 2026-12-18). speakmux is self-hosted
and bring-your-own-key only, for this reason among others: each user calls
Deepgram with their own key, under their own account. See
[decision record 0003](../adr/0003-bring-your-own-key.md).
