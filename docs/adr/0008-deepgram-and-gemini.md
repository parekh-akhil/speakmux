# 0008. The Deepgram and Gemini adapters

## Status

Accepted, 2026-12-18.

This record adds to [record 0002](0002-provider-manifests.md): the manifest
schema gains a third form of `auth`, `token` (point 1). It narrows the line of
the design (section 6) that says Gemini uses its Interactions endpoint and
returns 24 kHz WAV (point 2). The rest of records 0002 to 0007 stands. The
plan that builds this record is
[milestone 3](../plans/2026-12-18-m3-deepgram-and-gemini.md).

## Context

Every provider so far speaks OpenAI's wire format: Groq through the
OpenAI-compatible adapter, and any self-hosted server through the same code.
The provider traits (design section 5.2) were written to fit more than that,
and nothing has tested them against a provider that does not.

Deepgram and the Gemini API are the next two providers of the design, and both
have a free way in: a signup credit for Deepgram, a free tier for Gemini. Their
wire formats differ from OpenAI's and from each other:

- Deepgram takes a clip as the raw request body and its options in the query.
  Its key goes in `Authorization: Token <key>`, which neither form the
  manifest has (`bearer`, `header-key`) describes. A speech voice is named
  inside the model (`aura-2-thalia-en`). Without a language it assumes
  English. It has no free-text prompt, only key terms. It offers streaming,
  callbacks and options that summarise or redact.
- The Gemini API takes both sides through one endpoint, `interactions`, with
  a JSON body. A clip goes base64 in the body or as a file uploaded first.
  Speech comes back base64 in JSON. Its transcription takes a list of
  vocabulary terms, which Google says cannot be combined with word timings.
  It has no speed and no MP3 or Opus output. Its older `generateContent`
  endpoint is now called legacy, and Vertex AI signs in with a service account.

With Gemini, the gateway can speak Hindi and Gujarati through a real provider
for the first time (record 0007, under Consequences).

## Decision

### 1. Deepgram: REST, pre-recorded, with its own key header

- Speech to text is `POST https://api.deepgram.com/v1/listen`, the clip as
  the raw body with its MIME type, the options in the query. Speech is
  `POST https://api.deepgram.com/v1/speak`, a JSON body `{"text": ...}`, the
  options in the query.
- The key goes as `Authorization: Token <key>`. The manifest schema gains
  `auth = "token"` for this form.
- Streaming (the WebSocket endpoints, and Flux) and callbacks are out, as the
  design says for v1.

### 2. Gemini: the Interactions endpoint, audio inline

- Both sides use `POST https://generativelanguage.googleapis.com/v1beta/interactions`
  with the key in the `x-goog-api-key` header. The key is never put in the URL,
  which Google also accepts.
- A clip is sent inline, base64 in the JSON body. The Files API is not used:
  it is two calls and leaves a file on the account.
- Every request sets `"store": false`, so Google is not asked to keep the
  request and the answer.
- Vertex AI, the legacy `generateContent` endpoint and the Live API are not
  used.
- Speech comes back as WAV at 24 kHz unless the request asks for headerless
  PCM, the one other format the gateway takes from Gemini.

### 3. The models that count

| Provider | Speech to text | Speech |
| --- | --- | --- |
| Deepgram | `nova-3` | `aura-2` (point 4) |
| Gemini | `gemini-3.5-transcribe` | `gemini-3.8-flash-tts`, `gemini-3.8-flash-lite-tts` |

Other models are left out of the manifests. A chain may still name them,
without limits.

### 4. Deepgram speech: model `aura-2`, voice `thalia-en`

The gateway's model is `aura-2` and its voice is `thalia-en`; the adapter
sends `model=aura-2-thalia-en`. `GET /v1/audio/voices?model=deepgram/aura-2`
lists every voice with its language, and voice aliases (record 0007, point 1)
work as for Groq.

### 5. Deepgram speech to text without a language

A request with no language sends `detect_language=true`. Deepgram detects 35
languages, Hindi among them and Gujarati not, and reports what it found, which
makes `stt.language_detect` possible. For a language Nova-3 lacks, Deepgram
may fall back to an older model; the manifest note says so. A request with a
language sends `language=<code>` and no detection.

### 6. A prompt becomes a list of terms

Neither provider takes free text. The adapter splits `prompt` at commas and
line ends, trims each part, drops empty parts, and sends the rest as terms:
one `keyterm` each for Deepgram, the list `custom_vocabulary` for Gemini.
`stt.prompt` is `partial` with a note until a live run shows the terms are
used. A Gemini request with both a prompt and word timings is refused before
it is sent, with a fixed message.

### 7. The `base64` crate

`base64` becomes a direct dependency of `speakmux-providers`, at the version
reqwest already brings into `Cargo.lock` (0.23, MIT or Apache-2.0). It adds no
crate to the build. It comes in with the first code that uses it, Gemini's
speech to text.

### 8. What a live run sends, and on which accounts

- Deepgram: the signup credit. One live run is about twenty short calls, a few
  cents. The adapter does not send `mip_opt_out`; the provider page explains
  the field, and a switch for it is later work.
- Gemini: the free tier, where Google may use what is sent to improve its
  products. The live tests and the live run send only the clips in
  `testdata/audio/` and fixed sentences, which are public in this repository.
- Keys come from `DEEPGRAM_API_KEY` and `GEMINI_API_KEY` only. Live tests are
  ignored tests and the live run is a script started by hand; CI runs neither.

### 9. Smaller choices

- **Voices are fixed in code.** Deepgram's Aura-2 voices and Gemini's 30
  prebuilt voices are tables in each adapter, read from the providers' pages
  on a given day, as Groq's are. `voices()` makes no call, so `serve` calls no
  provider at start. Gemini's voices carry no language, because the model
  finds the language from the text.
- **Speech formats.** Deepgram: WAV, PCM at a rate it takes for `linear16`,
  MP3, Opus (in Ogg) and FLAC. Gemini: WAV and PCM; MP3 and Opus are
  `unsupported`. Every other format is refused before a call.
- **Speed.** Deepgram takes 0.7 to 1.5; a speed outside it is refused before
  a call. Gemini has none: `tts.speed` is `unsupported`, and a speed other
  than 1.0 is refused.
- **Language of speech.** Neither provider is sent `language`: Deepgram's is
  the voice's, and Gemini finds it from the text. The speech lists it as
  ignored, and the gateway's check against the model's `languages` still
  applies.
- **Instructions.** Gemini sends them as the `style` of a `speech_metadata`
  annotation, a short description of the delivery in words. Deepgram ignores
  them and says so.
- **Segments.** Deepgram's `utterances=true` gives the segments of
  `verbose_json`. Gemini has word timings and no segments, so its
  `stt.verbose` is `unsupported`.
- **Formatting.** Deepgram is sent `smart_format=true` on every request, so
  its text has punctuation and figures as Whisper's has. It costs nothing more.
- **Prices.** Deepgram's are per audio hour and per million characters, units
  the schema has. Gemini's speech price is per million audio tokens, which the
  schema has no unit for: its models get no `price` field, and a comment gives
  the price and its date. The unit is decided with cost estimates.
- **Shared code.** What the OpenAI-compatible adapter has for any HTTP
  provider (turning a failed send into an error, reading `retry-after`,
  removing a key from a message, building the key's header, and the checks
  that keep an account id out of a recording) moves to file modules under
  `crates/speakmux-providers/src/`, because every folder there is a provider
  to the manifest checker.

## Options turned down

- **Deepgram's WebSocket endpoints.** A clip-in, text-out gateway has no use
  for a stream in v1, and the design leaves streaming out.
- **`auth = "bearer"` for Deepgram.** Deepgram's bearer form takes a
  short-lived token, not the API key, so the manifest would say something
  false.
- **Gemini through Vertex AI.** It needs a service account, which v1 does not
  handle.
- **Gemini's legacy `generateContent` endpoint.** Google calls it legacy, and
  its speech and transcription models are documented on the Interactions
  endpoint.
- **The Files API for Gemini clips.** Two calls instead of one, and a file
  left on the account. The replay kit and the chain engine assume one request
  per clip.
- **Each Deepgram voice as its own model** (`deepgram/aura-2-thalia-en`).
  Ninety models, and an alias could no longer name an English and a Spanish
  voice of the same model.
- **`language=multi` when Deepgram gets no language.** It covers fewer
  languages and reports no language found.
- **Deepgram's English default when no language is sent.** A Hindi clip comes
  back as English words, with status 200.
- **`stt.prompt` unsupported for both.** An OpenAI client that sends a list
  of names and places as a prompt means those words, and the gateway can pass
  them on.
- **The whole prompt as one term.** Deepgram reads commas inside a term as
  part of it, and boosts nothing.
- **A hand-written base64 encoder.** More code to test, for no smaller build.
- **Sending `mip_opt_out` now.** Deepgram says opting out can change the
  price. A user should choose it, and the switch is later work.
- **Asking the providers for their voice lists at start.** `serve` would call
  every provider, and fail when one is down.

## Consequences

- The traits meet their first providers that are not OpenAI-shaped. If an
  adapter cannot be written without changing them, that is reported rather
  than worked around.
- The gateway can speak Hindi and Gujarati through Gemini, once the live run
  passes.
- A third and a fourth manifest join the checks. `auth = "token"` is a new
  value that tools reading manifests must accept.
- The shared modules mean a fix to how a send failure or a key in a message is
  handled reaches every HTTP adapter at once.
- Two voice tables can go out of date. They carry the date they were read,
  and a live run catches a voice that is gone.
- A Deepgram request with a prompt costs more: key terms are a paid add-on.
  The provider page says so.
- Gemini's free tier lets Google use what is sent. The provider page says so,
  and the tests send only what is public already.
- Capabilities stay `planned` until the maintainer's live run records real
  answers. The conformance tests that replay those recordings come after it.
- Some details of each provider can only be settled by a live call, such as
  the error a wrong Gemini key gets and whether Gemini takes `hi` as well as
  `hi-IN`. The plan names each one; the manifest notes record what the live
  run shows.

## Not decided here

- Streaming, callbacks, Deepgram's audio intelligence options and
  diarization.
- Voice design, cloned voices and Gemini's extended voice library.
- Confidence for Gemini and the language retry of design section 5.3.
- A switch for Deepgram's `mip_opt_out`, and the unit of Gemini's price.
