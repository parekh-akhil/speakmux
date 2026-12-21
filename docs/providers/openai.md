# OpenAI

[OpenAI](https://openai.com/api) serves `gpt-transcribe` for speech to text.
Its transcription endpoint is the OpenAI audio format itself, so speakmux
reaches it through the shared [OpenAI-compatible adapter](openai_compatible.md),
as the kind `openai`, with OpenAI's options.

The base URL is `https://api.openai.com/v1`. It is fixed: an entry of the
kind `openai` refuses a `base_url`. To reach another server that speaks the
OpenAI format, use the kind `openai_compatible`.

The kind serves **speech to text only**. A speech chain cannot name an
`openai` entry. See [Why no speech](#why-no-speech).

The provider is built from OpenAI's documentation at
<https://developers.openai.com/api/docs>, read on 2026-12-21, and tested
against answers written from its API reference. The project's owner stated on
2026-12-23 that the live tests against OpenAI have been done; the day of the
run was not given, and the recordings are not committed yet. Every capability it
serves therefore stays planned in [PROVIDERS.md](../../PROVIDERS.md) until
the tests replay OpenAI's own answers. See
[Run the live tests](#run-the-live-tests).

## Get a key

1. Sign in to OpenAI's platform and create an API key.
2. Add a paid balance. `gpt-transcribe` has no free tier: its model page
   lists "Free: not supported" for its rate limits.
3. Give the key to speakmux as the credential of the entry:

   ```toml
   [providers.openai]
   credentials = ["env:OPENAI_API_KEY"]
   ```

   It is sent as `Authorization: Bearer <key>`, never in the URL.

## Models

The price was read from the
[model page](https://developers.openai.com/api/docs/models/gpt-transcribe)
on 2026-12-21, and the limit from the
[speech-to-text guide](https://developers.openai.com/api/docs/guides/speech-to-text)
the same day.

| Model | Kind | Price | Limit |
| --- | --- | --- | --- |
| `gpt-transcribe` | Speech to text | $0.0045 a minute ($0.27 an hour) | 25 MB a file |

OpenAI's older transcription models, `whisper-1`, `gpt-4o-transcribe`,
`gpt-4o-mini-transcribe` and `gpt-4o-transcribe-diarize`, shut down on
2027-02-26, so they are not listed and the gateway knows no price or limit
for them.

OpenAI gives no list of the languages `gpt-transcribe` transcribes, so the
gateway refuses no language for it.

## Speech to text

A clip is sent in one multipart request, `POST /audio/transcriptions`, as
`file`, with `model` and `response_format=json`, the one format
`gpt-transcribe` returns. FLAC, MP3, MP4, MPEG, MPGA, M4A, Ogg, WAV and WebM
are accepted. The gateway refuses a file over 25 MB before it calls OpenAI.

| Request | Sent as |
| --- | --- |
| Language | `languages[]`, a list of one code. `gpt-transcribe` takes a list in place of `language`, and OpenAI asks that the two are not sent together. |
| Prompt | `prompt`, as OpenAI's own clients send it. `gpt-transcribe` also takes `keywords[]`, literal terms, which speakmux does not send. |

What the answer gives:

| Field | From OpenAI's answer |
| --- | --- |
| Text | `text` |
| Language | The first code of `languages`, the languages OpenAI found; none when the list is empty |
| Duration | `usage.seconds`, when OpenAI reports what it billed in seconds |
| Tokens | `usage`, when OpenAI reports what it billed in tokens |

### Timings

`gpt-transcribe` returns no segments and no word timings: OpenAI's reference
says `timestamp_granularities[]` is for `whisper-1` only. A request for
either, `verbose_json` included, is refused with `unsupported_capability`
before anything is sent, so a chain moves on to a provider that has them,
such as Groq or Deepgram. See [KNOWN_ISSUES.md](../../KNOWN_ISSUES.md).

## Why no speech

OpenAI's speech endpoint, `POST /audio/speech`, and its three models,
`tts-1`, `tts-1-hd` and `gpt-4o-mini-tts`, shut down on 2027-01-06. The
successor OpenAI names, `gpt-realtime-2.1-mini`, works only on its Realtime
API, a WebSocket session that speakmux does not use yet, and OpenAI's own
page says it is not a model of the speech endpoint. Speech through the
Realtime API is left for a later stage.

## Errors

The shared adapter maps OpenAI's errors by status:

| Status | speakmux reports |
| --- | --- |
| 401, 403 | `provider_auth` |
| 402, 429 | `provider_quota` |
| 413 | `input_too_large` |
| 400, 404, 422 | `invalid_request` |
| Any other | `provider_error` |

A client gets the code and a fixed message, never OpenAI's text. A
`retry-after` header of whole seconds is passed on as the wait.

## Test a key

The web page's key test reads `GET /models`, which costs nothing, and shows
`gpt-transcribe` when the key may use it. The rest of OpenAI's list, its chat
and image models among them, is left out.

## What OpenAI billed

OpenAI reports its costs by day only, to an admin key. With
`[billing.openai]` in the settings file, the gateway reads the last seven
days once an hour and **Usage** shows each day beside that day's estimates.
See [configuration.md](../configuration.md#billingopenai) and
[decision record 0012](../adr/0012-openai-daily-costs.md).

## Not supported

- Speech, as above.
- Streaming, diarization, translation and the Realtime API.
- Segments, word timings and confidence.

## Run the live tests

The live tests need a key in the environment variable `OPENAI_API_KEY`, of an
account with a paid balance. They are skipped by default and never run in
CI. In PowerShell:

```powershell
$env:OPENAI_API_KEY = "<your key>"
cargo test -p speakmux-providers --lib openai::live -- --ignored --test-threads=1 --skip live_daily_costs_are_read
```

One run transcribes five short clips from `testdata/audio`, sends one request
with a key OpenAI does not know and one for a model it does not have, and
reads the list of models once. At the listed price the clips cost well under
one cent.

Set `$env:SPEAKMUX_RECORD = "1"` to save the answers under
`crates/speakmux-providers/src/openai/recordings/`, with those of the Hindi
clip in `hi/`; any other value saves nothing. OpenAI's answers carry no id of
the call in their bodies, and the headers that do are never saved. An answer
whose body holds anything like an id of an organisation, a project, a user,
a request or a key is not saved and fails the test. A test checks every
saved recording the same way on every run.

The rate-limit answer, `error_quota`, is not provoked. It is built from the
error shape of OpenAI's reference and says so in its note. It is written by
the same command with `SPEAKMUX_RECORD` set to `1`.

Read every file under `recordings/` before you commit it. None is committed
yet.

The costs reader has a live test of its own, which needs an admin key in
`OPENAI_ADMIN_KEY`. It reads the last seven days, prints the dollars of speech
to text of each day and the name of every line item OpenAI gave, and saves
nothing. It costs nothing:

```powershell
$env:OPENAI_ADMIN_KEY = "<your admin key>"
cargo test -p speakmux-providers --lib openai::live::live_daily_costs_are_read -- --ignored --nocapture
```

## Terms

Use of OpenAI's API is subject to its
[services agreement](https://openai.com/policies/services-agreement/).
speakmux is self-hosted and bring-your-own-key only: each user calls OpenAI
with their own key, under their own account. See
[decision record 0003](../adr/0003-bring-your-own-key.md).
