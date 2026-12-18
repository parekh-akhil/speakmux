# speakmux Milestone 3 (Deepgram and Gemini) Implementation Plan

**Goal:** Two providers whose wire formats are not OpenAI's, Deepgram and the Gemini API, each serving speech to text and text to speech through the same traits as Groq, verified against recorded answers, live calls and a live run through the gateway. With Gemini, the gateway speaks Hindi and Gujarati for the first time.

**Architecture:** `speakmux-providers` gains two adapters with code of their own, `deepgram` and `gemini`, each in its own folder with a manifest, recordings, a voice table, live tests and conformance tests. The pieces the OpenAI-compatible adapter already has for any HTTP provider (turning a failed send into an error, reading `retry-after`, removing a key from a message, the checks that keep an account id out of a recording) move to shared file modules, so three adapters use one copy. The registry gains two kinds with fixed addresses. `speakmux-core` changes only where a decision below says so. The traits do not change: if an adapter cannot be written without changing them, stop and report it, because that is what this milestone is meant to find out.

**Tech Stack:** Rust, reqwest, serde_json, base64 (Decision 7); wiremock for tests; the OpenAI Python SDK for the live run.

**Spec:** `docs/design.md` sections 5.2, 6, 7 and 9 (milestone 3), decision records 0002, 0003 and 0004, and decision record 0008, which Task 1 writes from the section "Decisions" below.

**Depends on:** the pull request of milestone 2d merged.

## What was built differs from this plan

The owner approved the eight decisions below as recommended on 2026-12-18. The provider details
marked "to verify" were then checked against the providers' own documentation on 2026-12-18; each
is now stated where it stood, with its page, and what only a live call can show is marked "to verify
on the live run". These facts changed the plan:

- **Gemini errors.** The Interactions endpoint has an error shape of its own,
  `{"error": {"code": "<snake_case>", "message": "..."}}`, and answers a missing, wrong or expired
  key with 401 `authentication`, not 400 `API_KEY_INVALID`; it documents 402 `payment_required` and
  no `RetryInfo` detail and no `retry-after` header on a 429
  (https://ai.google.dev/gemini-api/docs/api-errors). The 400 `API_KEY_INVALID` form and
  `RetryInfo` belong to the legacy `generateContent` endpoint
  (https://ai.google.dev/gemini-api/docs/generate-content/api-errors). Hard cases 1 and 5 and the
  error mapping of Task 6 now follow the Interactions shape; a 400 that names `API_KEY_INVALID` is
  still read as `Auth` until the live run shows which form arrives. A 400 `failed_precondition`
  (the free tier is not offered in the caller's region, or the project needs billing) is `Quota`,
  not `InvalidRequest`: it is about the account behind the key, so the chain moves on, as for a
  402.
- **Gemini language codes.** The transcription page lists region tags (`hi-IN`, `gu-IN`, `en-US`)
  and does not say whether a bare `hi` is taken. The adapter sends the request's code unchanged, as
  planned; the live tests send the bare codes, and a refusal there changes the adapter.
- **Gemini word timings and voice.** The transcription page puts `timestamp_granularities` inside
  `mode`; the API reference lists it beside `mode` in `transcription_config`. The speech page's
  example sends `generation_config.speech_config`; the API reference names the field
  `structured_speech_config`. The plan keeps the pages' examples; the live run decides.
- **Gemini sizes.** The audio page gives 20 MB per request; the file input page gives 100 MB per
  payload. The transcription model's `max_bytes` takes the smaller. A request is at most one hour of
  audio, and 30 minutes with word timings. The transcription page shows only the Files API and
  recommends it for recordings longer than a few seconds; the API reference and the audio page allow
  inline `data`, which Decision 2 uses. That the transcription model takes inline audio is to verify
  on the live run.
- **Deepgram errors.** A 422 means the upload was cut short, so it is `Upstream`, not
  `InvalidRequest`. Some errors use `{"category", "message", "details", "request_id"}` instead of
  `{"err_code", "err_msg", "request_id"}`, so the message is read from either.
- **Deepgram costs.** Keyterm prompting is an add-on, $0.0013 a minute on pay-as-you-go
  (https://deepgram.com/pricing), so a request with a prompt costs more; Decision 6 stands and the
  provider page says so. Smart formatting is included at no cost.
- **Deepgram speech.** PCM is refused before sending unless its rate is one Deepgram takes for
  `linear16` (8000, 16000, 24000, 32000 or 48000 Hz). Deepgram says `speed` is not yet supported in
  every language.
- **The `base64` crate (Task 2).** Nothing in Task 2 encodes or decodes base64, so the crate is
  added in Task 6, with Gemini's speech to text, the first code that uses it: version 0.23.1, the
  one reqwest already brings into `Cargo.lock`.
- **`auth = "token"` (Task 2).** `PROVIDERS.md` shows no `auth`, so the generator has nothing to
  print for it; the tests read every form of `auth` from a manifest instead.
- **Recordings and conformance.** No recording can be made until the owner's recording run.
  Tasks 5 and 8 therefore write the live tests, the scrubbers and the check that every recording is
  clean, and the manifests keep their capabilities `planned` (or `unsupported` where the plan says).
  The `provider_conformance!` tests and the status changes come after the owner's recording run.
- **Deepgram's manifest and kind come with Task 3.** The manifest checker needs a
  `provider.toml` in every folder under `crates/speakmux-providers/src/`, and the registry tests
  need a kind for every folder that has one, so the `deepgram` folder brings both with its first
  commit. In Task 3 the kind serves speech to text only and the manifest's `[tts]` gives the
  reason; Task 4 gives the kind both sides and the manifest its speech capabilities and the
  `aura-2` model; Task 5 completes the manifest. `check-manifests` prints `3 manifests ok` from
  Task 3 on, and `PROVIDERS.md` is regenerated with each of the three commits.
- **Key terms (Task 3).** Splitting a prompt into key terms is a shared file module,
  `key_terms.rs`, so that Gemini's `custom_vocabulary` can use the same rule.
- **Deepgram speech to text and raw PCM (Task 3).** A clip of raw PCM is refused before it is
  sent, with `UnsupportedFormat`: Deepgram needs its encoding and rate in the query, and no live
  call has checked them. An empty language counts as none and asks for detection.
- **Deepgram speech (Task 4).** Ogg (other than Opus in Ogg), WebM and MPEG-4 audio are refused
  before sending with `UnsupportedCapability`, and PCM at a rate Deepgram does not take for
  `linear16` with `UnsupportedFormat`. A model other than `aura-2` has no voice table, so it takes
  any voice, joined to the model as for `aura-2`. A speed of exactly 1.0 is not sent; a speed
  outside 0.7 to 1.5, or one that is not a number, is refused. Besides a JSON or empty answer, a
  WAV request answered with something that is not a WAV file, and a PCM request answered with a
  WAV file, are `InvalidResponse`. `aura-2` lists FLAC among its output formats, as the adapter
  asks for it.
- **Deepgram live tests, scrubber and manifest (Task 5).** Steps 3 and 4 wait for the owner's
  recording run: the live tests are written and not run, no recording is committed (the folder
  `recordings/` is made by the first run with `SPEAKMUX_RECORD=1`), and there are no
  `provider_conformance!` tests yet. The test that checks every recording reads whatever the folder
  holds, `hi/` and `gu/` included, and holds nothing while it is empty. The manifest keeps every
  capability `planned`; `live_test` says the tests are written and not run, and `docs_page` is
  `done`. Besides the plan's clips, the live tests also call `stt.language_detect` (the English
  and Hindi clips) and `stt.confidence`, so their answers can be recorded too, and `tts.voices`
  speaks with the first voice of each of the seven languages. PCM is asked for at the kit's default
  rate, 24000 Hz. The scrubber also replaces `metadata.transaction_key` unless it reads
  `deprecated`, skips an id that is already zeros so that a saved recording passes unchanged, and
  refuses an answer that still holds a UUID other than a model's (`metadata.models` and the keys of
  `metadata.model_info`). The documented `error_quota` has its `request_id` as zeros and no
  `retry-after`, which Deepgram does not document. The live tests' cases are also run by the kit's
  checks against hand-written answers, so the fields they name (`language`, `keyterm`, `speed`) are
  checked before any live call. The commit message says what is there now:
  `feat(providers): Deepgram manifest, live tests and page`.
- **Gemini's manifest and kind come with Task 6**, as Deepgram's came with Task 3: the kind
  `gemini` serves speech to text only and the manifest's `[tts]` gives the reason until Task 7.
  `check-manifests` prints `4 manifests ok` from Task 6 on.
- **Gemini speech to text (Task 6).** `stt.verbose` is `unsupported` from Task 6 on, with the
  generated `unsupported_stt_verbose` test, which needs no recording; the conformance call that
  generates it lists no `cap` entries until the owner's recording run. A clip of raw PCM is refused
  before sending with `UnsupportedFormat`, as for Deepgram: Gemini would need its rate and channels,
  and no live call has checked them. MP3 is sent as `audio/mp3` and MPEG-4 audio as `audio/m4a`,
  the names in the API reference's list. An empty language counts as none, and `generation_config`
  is left out when it would be empty. A prompt whose parts are all empty has no terms, so it may go
  with word timings. An interaction whose status is not `completed` is `Upstream` (status 200); one
  with no status, or that cannot be read, is `InvalidResponse`. The text parts of every
  `model_output` step are joined with nothing between them. The body is written into a buffer sized
  from the start for the clip's base64 and every string of the request escaped at most, and the
  base64 is written straight into it, so it is made once and the buffer never grows. The
  manifest's languages are the region tags of Google's transcription page; the gateway compares
  the first part of a code, so a request for `hi` passes its check.
- **Gemini speech (Task 7).** The kind `gemini` serves both sides from Task 7 on, and
  `tts.speed`, `tts.format_mp3` and `tts.format_opus` are `unsupported` with their generated
  `unsupported_` tests, which need no recording. FLAC, Ogg, WebM and MPEG-4 audio output are
  refused before sending with `UnsupportedCapability`, and PCM at a rate other than the three the
  speech page shows (8000, 16000 and 24000 Hz) with `UnsupportedFormat`. WAV is asked for without
  `sample_rate`, at Gemini's own 24000 Hz. Blank instructions send no annotation. A model other
  than the two speech models has no voice table and takes any voice, as for Deepgram. The base64
  of an answer is borrowed from the answer and decoded once. The speech models' languages are
  Google's language names written as ISO 639 codes, as the manifest's comment says; the lite
  model lacks the 29 that Google marks as the other model's only. `chunking` stays `planned`:
  Google states no limit on the text, so no `max_chars` is set.
- **Gemini live tests, scrubber and manifest (Task 8).** As for Deepgram in Task 5, Step 3 waits
  for the owner's recording run: the live tests are written and not run, no recording is committed
  (the first run with `SPEAKMUX_RECORD=1` makes `recordings/`, with `hi/`, `gu/` and `lite/`), and
  the `provider_conformance!` call lists no `cap` entries yet; its `unsupported` list is the one of
  Step 4, already there from Tasks 6 and 7. The manifest keeps the statuses of Tasks 6 and 7;
  `live_test` says the tests are written and not run, and `docs_page` is `done`. `stt.sync` is
  called on all three weather clips, and the PCM tests ask for 24000 Hz, the kit's default rate.
  `tts.voices` also speaks once with the last listed voice, Vindemiatrix. Three more live tests,
  `gemini::live::forms`, send both forms of each field the documentation disagrees on (word timings
  inside or beside `mode`, `speech_config` or `structured_speech_config`, and `hi` or `hi-IN`),
  print what Google made of each, save nothing, and fail when the adapter's form is not taken,
  naming the form that worked. One run makes 30 requests. The scrubber replaces the interaction
  `id` after `interactions/` and each step `id` after `step_`, skips an id that is already zeros,
  and refuses an answer that still holds another interaction id, a project number
  (`projects/` and a digit) or what starts as a Google API key (`AIza`); the base64 of a speech
  answer is not searched as text but decoded, and the notes of a WAV file in it are searched as
  Groq's audio is. `error_quota` is built from the error shape and the code `rate_limit_exceeded`
  of Google's errors page; its message is written for it, since Google shows no example, and its
  note says so. The live tests' cases are also run by the kit's checks against hand-written
  answers. The commit message says what is there now:
  `feat(providers): Gemini manifest, live tests and page`.
- **End to end (Task 9).** The offline tests,
  `server_deepgram_end_to_end.rs` and `server_gemini_end_to_end.rs`, answer
  from local servers with answers written by hand from the providers'
  documented shapes, since no recording exists yet; each file's header says
  so. Their helpers (the adapters built by `provider_at` against local
  servers, the gateway over them, and the checks that nothing secret leaves
  it) are a shared test module, `server_adapters`. Beside the cases of Step 1,
  they cover a chain that falls back from Groq to Deepgram on both sides and
  from Groq to Gemini for speech to text, Deepgram's language detection, key
  terms and timings, Gemini's PCM, instructions, key terms and word timings,
  what each adapter refuses before a call, and that no key, prompt term,
  text, provider message or provider address is in an answer, a header or a
  log line. The live-run scripts keep the checks of Step 2 and add, at no
  cost or a request each: for Deepgram, FLAC among the formats and a speed of
  2.0 refused without a call; for Gemini, the fallback of a chain whose first
  target has a key Google rejects (which shows the form of Google's answer
  to a wrong key through the gateway), a prompt with word timings and MP3,
  both refused without a call, and its languages sent as bare codes.
  `openai_sdk.py` also gains `--pause SECONDS`, a wait before each check, for
  the free tier's rate limits. One Deepgram run makes 16 requests (one with a
  rejected key) and one Gemini run 12 (one with a rejected key);
  `scripts/e2e/README.md` gives the steps. The Groq checks of the script are
  unchanged but for a shared helper. Running the script again (Step 3) needs
  a Groq key, so it is the owner's to do with the live runs of Step 5; the
  offline Groq end-to-end tests pass with the rest. The commit of Step 5
  waits for those runs.
- **Documentation (Task 10).** Written before the live runs, so it says
  what is built and tested offline, and that every capability of Deepgram
  and Gemini stays `planned` until those runs. The README's status names the
  three providers and says only Groq has been checked against the provider.
  Its line on Hindi and Gujarati speech is kept, reworded: Gemini's speech
  models list both languages and the gateway sends such text to them, but no
  run has heard the result; it is dropped once the Gemini run passes.
  `docs/configuration.md` gains a table of the kinds with their addresses,
  `docs/api.md` notes what each provider does with the fields and what it
  refuses, with links to the provider pages, and its line on the language of
  speech now says that no adapter sends it. `testdata/audio/README.md` lists
  `gu-weather.wav` as used by the live tests of Deepgram and Gemini and the
  live script.
- **Limits kept and documented (Tasks 3, 6 and 8).** `SttDetail` has a fourth value,
  `WordsAndSegments`, for a request that asks for both; `Words` now means words alone. Gemini
  refuses `WordsAndSegments` as it refuses `Segments`, so a chain moves on; the OpenAI-compatible
  adapter sends both as it sent `Words`, and Deepgram refuses both as before. `KNOWN_ISSUES.md`
  records the limit and what a fix would need. Neither adapter counts key terms: Deepgram takes 500 tokens of
  terms per request and Gemini 1,000 terms, and a prompt over either goes to the provider, whose
  refusal, a 400, does not fall back. Gemini's transcription languages are Google's region tags, so
  a client's `zh` (Mandarin is `cmn-Hans-CN`) or `no` (`nb-NO`) is refused with
  `unsupported_language`; no other code is added before a live call checks it. FLAC from Deepgram
  is asked for by the live-run script only, not by a live test of the adapter. A Gemini answer with
  no text part is `InvalidResponse` and one with empty text an empty transcript; which one Google
  sends for silence is left to the live run.

## Decisions

Points marked **(owner)** change or narrow the design, add a dependency, pick a wire protocol, set the scope or touch the cost or terms of a live run. They need the owner's approval with this plan. Each has a recommended answer and the reason for it.

### 1. Deepgram: REST, pre-recorded, with its own key header **(owner)**

- Speech to text: `POST https://api.deepgram.com/v1/listen`, the audio as the raw request body with its MIME type, the options in the query. Speech: `POST https://api.deepgram.com/v1/speak`, a JSON body `{"text": ...}`, the options in the query. Both documented at https://developers.deepgram.com/reference/speech-to-text/listen-pre-recorded and https://developers.deepgram.com/reference/text-to-speech/speak-request.
- The key goes as `Authorization: Token <key>`. The manifest schema gains `auth = "token"` for this form, because neither `bearer` nor `header-key` describes it.
- Streaming (the WebSocket endpoints, and Flux, which is streaming only) is out, as design section 2 says for v1. So are callbacks.
- **Recommended: yes.** It is the one Deepgram form that fits a clip-in, text-out gateway, and a new `auth` value keeps the manifest true.

### 2. Gemini: the Gemini API's Interactions endpoint, audio inline **(owner)**

- Both sides use `POST https://generativelanguage.googleapis.com/v1beta/interactions` with the key in the `x-goog-api-key` header, as https://ai.google.dev/gemini-api/docs/speech-generation and https://ai.google.dev/gemini-api/docs/transcribe show. The key is never put in the URL, which Google also accepts.
- A clip is sent inline, base64 in the JSON body (`{"type": "audio", "data": ..., "mime_type": ...}`, https://ai.google.dev/api/interactions-api). The Files API (upload, then refer to the file) is not used: it is two calls and leaves a file on the account.
- Every request sets `"store": false`, so Google is not asked to keep the request and the answer for later retrieval.
- Not used: Vertex AI (service-account sign-in, a v1 non-goal), the older `generateContent` endpoint, which Google now calls legacy, and the Live API.
- **Recommended: yes.** It is the endpoint Google documents for both sides today, it needs only an API key, and inline audio keeps one request per clip, which the replay kit and the chain engine assume.

### 3. The models that count for this milestone **(owner)**

| Provider | Speech to text | Text to speech |
| --- | --- | --- |
| Deepgram | `nova-3` | `aura-2` (Decision 4) |
| Gemini | `gemini-3.5-transcribe` | `gemini-3.8-flash-tts`, `gemini-3.8-flash-lite-tts` |

Other models (Nova-2, Deepgram's hosted Whisper, Aura 1, older Gemini speech previews) are left out of the manifests. A chain may still name them, without limits.

**Recommended: these five.** They are the current models of each provider, and each live model costs a live call per release.

### 4. Deepgram speech: model `aura-2`, voice `thalia-en` **(owner)**

Deepgram names a speech voice inside the model: `model=aura-2-thalia-en`. The gateway's request has a model and a voice. Options:

- **A (recommended):** the gateway model is `aura-2` and the voice is `thalia-en`; the adapter sends `model=aura-2-thalia-en`. `GET /v1/audio/voices?model=deepgram/aura-2` lists every voice, each with its language, and voice aliases work as for Groq.
- B: each voice is its own model (`deepgram/aura-2-thalia-en`) and `voice` repeats it: ninety models.

A, because it is the OpenAI shape the gateway already speaks, and one alias can then name an English and a Spanish voice of the same model.

### 5. Deepgram speech to text without a language **(owner)**

Deepgram assumes English when a request names no language, so a Hindi clip comes back as English words. Options:

- **A (recommended):** send `detect_language=true` when the request has no language. Deepgram detects 35 languages, Hindi among them and Gujarati not (https://developers.deepgram.com/docs/language-detection), and reports `detected_language`, which makes `stt.language_detect` possible. For a language Nova-3 lacks it may fall back to an older model; the manifest note says so.
- B: send `language=multi`, Nova-3's mode for speech that changes language. It covers fewer languages and reports no detected language.
- C: send nothing and keep Deepgram's English default.

A, because a missing language then means "find it", as it does for Groq, and the answer says what was found. A request with a language sends `language=<code>` and no detection.

### 6. A prompt becomes a list of terms **(owner)**

Neither provider takes free text. Deepgram Nova-3 takes `keyterm`, repeated once per term; Gemini takes `custom_vocabulary`, a list of terms, which Google says cannot be combined with word timings. Options:

- **A (recommended):** the adapter splits `prompt` at commas and line ends, trims each part, drops empty parts, and sends the rest as terms. `stt.prompt` is `partial` with a note until the live run shows the terms are used. A Gemini request with both a prompt and word timings is refused before it is sent, with a fixed message.
- B: `stt.prompt` is `unsupported` for both, and a prompt is refused.
- C: the whole prompt is sent as one term.

A, because an OpenAI client that sends "Priya Deshmukh, Ahmedabad" as a prompt means those words, and the gateway can pass them on.

### 7. The `base64` crate **(owner)**

Gemini wants a clip in base64 and returns speech in base64. `base64` 0.23 is already in `Cargo.lock` through reqwest, under MIT or Apache-2.0, so making it a direct dependency of `speakmux-providers` adds no new crate to the build.

**Recommended: yes**, at the version reqwest uses. A hand-written encoder is more code to test for no smaller build.

### 8. What a live run sends, and on which accounts **(owner)**

- Deepgram: the signup credit, $200 with no card and no expiry (https://deepgram.com/pricing, read 2026-12-18). Nova-3 costs $0.0048 a minute (monolingual) or $0.0058 (multilingual), keyterm prompting $0.0013 a minute more, and Aura-2 $0.030 per 1,000 characters, so one live run of about twenty short calls is a few cents of credit. The adapter does not send `mip_opt_out`, which defaults to `false` and applies to speech to text and speech alike. Deepgram's API reference says to check the pricing impact before setting it to `true`; its program page and pricing page state no figure (https://developers.deepgram.com/docs/the-deepgram-model-improvement-partnership-program). The provider page explains the field, and a switch for it is left to a later milestone.
- Gemini: the free tier. Google's pricing page marks free-tier data as "Used to improve our products" and paid-tier data as not (https://ai.google.dev/gemini-api/docs/pricing); the copy read on 2026-12-18 does not yet list the three models of Decision 3, so their free tier and prices are to verify on the live run's day. The live tests and the live run send only the clips in `testdata/audio/` and fixed sentences, which are public in this repository already.
- Keys come from `DEEPGRAM_API_KEY` and `GEMINI_API_KEY` only. Live tests are ignored tests and the live run is a script started by hand; CI runs neither.

**Recommended: yes to all four points.** Nothing private leaves the machine, the cost is cents, and the default of each provider is kept until a user can choose.

### 9. Smaller choices, decided here

- **Voices are fixed in code.** Deepgram's Aura-2 voices (90 on 2026-12-18, in seven languages: 41 English, 17 Spanish, 9 Dutch, 2 French, 7 German, 9 Italian, 5 Japanese, https://developers.deepgram.com/docs/tts-models) and Gemini's 30 prebuilt voices are tables in each adapter, read from the docs on the day, as Groq's are. `voices()` makes no call, so `serve` calls no provider at start. Gemini's voices carry no language, because the model finds the language from the text.
- **Speech formats.** Deepgram: WAV as `encoding=linear16&container=wav`, PCM as `encoding=linear16&container=none&sample_rate=<rate>`, MP3 as `encoding=mp3`, Opus as `encoding=opus` (Ogg), FLAC as `encoding=flac`; every other format is refused. Gemini: WAV (`audio/wav`, its default) and PCM (`audio/l16`, with `sample_rate`); MP3 and Opus are `unsupported`. Deepgram's rates, from https://developers.deepgram.com/docs/tts-media-output-settings: `linear16` takes 8000, 16000, 24000 (its default), 32000 or 48000 Hz, so PCM at any other rate is refused before sending; MP3 is fixed at 22050 Hz and Opus (in Ogg) at 48000 Hz, and neither takes `sample_rate`; FLAC takes 8000, 16000, 22050, 32000 or 48000 Hz. A rate or container Deepgram refuses comes back as 400 `INVALID_QUERY_PARAMETER`.
- **Speed.** Deepgram has `speed` from 0.7 to 1.5, default 1, "not yet supported in all languages" (https://developers.deepgram.com/reference/text-to-speech/speak-request); a speed outside it is refused before it is sent. Gemini has none: `tts.speed` is `unsupported`, and a speed other than 1.0 is refused, as for Groq.
- **Language of speech.** Deepgram's language is the voice's, and Gemini finds it from the text, so neither is sent `language`; the speech lists it as ignored. The gateway's language check against the model's `languages` still applies.
- **Instructions.** Gemini sends them as the `style` of a `speech_metadata` annotation. The speech page calls `style` the turn's delivery in words ("cheerful and friendly", "whispered urgently"), and asks that it stay short and not change age, gender or accent (https://ai.google.dev/gemini-api/docs/speech-generation). Deepgram ignores them and says so.
- **Segments.** Deepgram's `utterances=true` gives the segments of `verbose_json`. Gemini documents word timings and no segments, so its `stt.verbose` is `unsupported`.
- **Formatting.** Deepgram is sent `smart_format=true` on every request, so its text has punctuation and figures like Whisper's; smart formatting turns on punctuation, adds `punctuated_word` to each word, and is included at no cost (https://developers.deepgram.com/docs/smart-format, https://deepgram.com/pricing).
- **Prices.** Deepgram's are per audio hour and per million characters, units the schema has. Gemini's speech price is per million audio tokens, which the schema has no unit for: the models get no `price` field, and a comment gives the price and its date. The unit is decided with cost estimates, in milestone 5. The research file says Gemini's speech prices double on 2027-01-01; Google's pricing page read on 2026-12-18 states no such change and does not list these models yet, so the price and its date are to verify on the live run's day.
- **Shared code** lives in file modules under `crates/speakmux-providers/src/`, because every folder there is a provider to the manifest checker.

### Not in this plan

- Streaming, callbacks, Deepgram's audio intelligence options (summaries, topics, redaction), diarization.
- Voice design, cloned voices and Gemini's extended voice library.
- Confidence for Gemini and the language retry of design section 5.3.
- A switch for Deepgram's `mip_opt_out`, outbound proxies, pass-through and cost estimates.

## Global Constraints

- Every constraint of the earlier plans holds: Apache-2.0; no `unwrap`, `expect`, `panic!`, `todo!()`, `unimplemented!()` or `dbg!` outside tests and the test kit; `missing_docs` denied, with fallible functions saying how errors arise; files under about 400 lines and functions under about 50; LF line endings; conventional commits; no attribution lines in commits or pull requests.
- No secret leaves the adapter. A key, a provider's error text, a provider URL with its query, a request body, audio or text never appears in an HTTP answer, a header or a log line of the gateway. A provider's text reaches the log only as `log_provider_messages` allows. Deepgram's query holds the prompt's terms, so a send error never repeats the URL.
- Tests run without a key and without the network. Replay servers listen on 127.0.0.1. Live tests are `#[ignore]`, named `live_...`, and read the key from an environment variable.
- A recording is a real answer captured with the maintainer's account, except a rate-limit answer, which is built from the provider's documented shape and says so in its `note`. Request ids, interaction ids and anything else tied to an account are replaced before saving, and the edit is declared in the `note`.
- A new dependency passes `cargo deny check`. `deny.toml` and `.github/` are not edited; if a licence is refused, stop and report it.
- The provider facts in this plan were checked against the providers' docs on 2026-12-18, each with its page. What only a live call can show is marked "to verify on the live run": confirm it against the live API in Tasks 5 and 8, and write what differs in the manifest notes and at the top of this plan.

## Hard cases

1. Gemini's Interactions endpoint answers a missing, wrong or expired key with 401 and the code `authentication` (https://ai.google.dev/gemini-api/docs/api-errors); its legacy endpoint answered 400 with the reason `API_KEY_INVALID`. The adapter returns `Auth` for both, never `InvalidRequest`, so the chain sets the key aside; which form arrives is to verify on the live run. (Task 6)
2. Gemini answers 200 with an interaction whose `status` is not `completed`, or with no audio or text step: `Upstream` or `InvalidResponse`, never an empty transcript or empty audio. (Tasks 6, 7)
3. Base64 that does not decode, or a Gemini speech answer that is not a WAV file when WAV was asked: `InvalidResponse` with a fixed message that holds nothing of the body. (Task 7)
4. Deepgram 200 with no channel or no alternative: `InvalidResponse`. A clip of silence with an empty transcript is a success with empty text. (Task 3)
5. A 429 from Gemini's Interactions endpoint documents neither a `RetryInfo` detail nor a `retry-after` header, only the codes `rate_limit_exceeded`, `quota_exceeded` and `too_many_requests` and the advice to back off (https://ai.google.dev/gemini-api/docs/api-errors): the adapter reads `retry-after` when present, else gives `None`; what a real 429 carries is to verify when one is seen. Deepgram's documented 429 bodies (`TOO_MANY_REQUESTS` for speech to text, `Too Many Requests` for speech) mention no header either (https://developers.deepgram.com/docs/errors); a Deepgram 429 reads `retry-after` as Groq's does. (Tasks 3, 6)
6. A clip at the gateway's largest body: the base64 copy and the JSON around it take memory in proportion, with no second copy of the JSON. (Task 6)
7. A send failure, a timeout or a connection refused: `Timeout` or `Transport`, with a message that holds no URL, query, key or term of the prompt. (Task 2)

---

### Task 1: Decision record 0008

**Files:** create `docs/adr/0008-deepgram-and-gemini.md`; modify `docs/adr/README.md`, `docs/design.md` (sections 6 and 9)

- [ ] **Step 1:** Write the decisions above in the form of record 0007, with the options turned down and why. Status: accepted, with the date the owner approved this plan.
- [ ] **Step 2:** In design section 6, replace "Gemini uses its Interactions endpoint and returns 24 kHz WAV" with what record 0008 says. In section 9, mark milestone 3 as in progress with a link to this plan.
- [ ] **Step 3:** Commit `docs: decision record 0008 on the Deepgram and Gemini adapters`.

### Task 2: Shared adapter pieces

**Files:**
- Create: `crates/speakmux-providers/src/upstream.rs`, `crates/speakmux-providers/src/recording_check.rs` (test only)
- Modify: `openai_compatible/error.rs`, `openai_compatible/mod.rs`, `groq/scrub.rs`, `groq/scrub/wav.rs`, `lib.rs`, `Cargo.toml` (workspace and crate, `base64`)
- Modify: `crates/speakmux-core/src/manifest/types.rs` (`Auth::Token`), its tests, `crates/speakmux-providers/template/provider.toml`, `docs/contributing/add-a-provider.md`

**Produces:**
- `upstream::from_send(&reqwest::Error) -> ProviderError`, `upstream::retry_after(&HeaderMap) -> Option<Duration>`, `upstream::redact(&str, &str) -> String`, and `upstream::header_value(prefix, credential) -> Result<HeaderValue, ProviderError>`, which builds a sensitive header and refuses an empty or unsendable key with a fixed `Auth` refusal.
- `recording_check`: the parts of `groq/scrub` that are not about Groq: search the text chunks of a WAV answer, replace one JSON string field with zeros and refuse when it is not found exactly once, refuse a body that says JSON and is not.
- `Auth::Token`, written `token`: `Authorization: Token <key>`.

- [ ] **Step 1: Write failing tests:** `auth = "token"` parses and the generator prints it; `header_value` with each refused key; the existing Groq and OpenAI-compatible tests pass unchanged.
- [ ] **Step 2:** Move the code. The OpenAI-compatible adapter and Groq use the shared modules; nothing they send or return changes.
- [ ] **Step 3:** Add `base64` to the workspace and the crate. Run the full check list, `cargo deny check` included.
- [ ] **Step 4:** Commit `refactor(providers): share the HTTP and recording helpers between adapters`.

### Task 3: Deepgram speech to text

**Files:**
- Create: `crates/speakmux-providers/src/deepgram/mod.rs`, `stt.rs`, `error.rs`, `tests.rs`, `tests/stt.rs`, `tests/errors.rs`
- Modify: `crates/speakmux-providers/src/lib.rs`

**Produces:** `pub const BASE_URL: &str = "https://api.deepgram.com/v1";`, `pub struct Deepgram`, `pub fn provider(context) -> Result<Deepgram, ProviderError>`, `pub fn provider_at(base_url, context) -> Deepgram`, and `impl SttProvider for Deepgram`.

Request mapping: `POST {base}/listen?model=<model>&smart_format=true`, the clip as the body with its MIME type. `language=<code>` when the request has one, else `detect_language=true` (Decision 5). One `keyterm=<term>` per term of the prompt (Decision 6). `SttDetail::Segments` and `Words` add `utterances=true`.

Answer mapping, from https://developers.deepgram.com/docs/pre-recorded-audio, https://developers.deepgram.com/docs/utterances and https://developers.deepgram.com/docs/language-detection (the exact answer is to verify on the live run): text from `results.channels[0].alternatives[0].transcript`; `confidence` (0 to 1) from the same alternative; `words` from its `words` (`word`, `start`, `end`, `confidence`, and `punctuated_word`, which smart formatting adds; else `word`); `segments` from `results.utterances` (`start`, `end`, `confidence`, `channel`, `transcript`, `words`, `id`); `duration_seconds` from `metadata.duration`; `language` from `results.channels[0].detected_language` (with `language_confidence` beside it), else the language sent. The clip goes as the raw body with its MIME type as `Content-Type` (the docs' example: `audio/wav`); Deepgram takes up to 2 GB and stops a request after 10 minutes of processing with 504.

Error mapping, from https://developers.deepgram.com/docs/errors: 401 (`INVALID_AUTH`, `INSUFFICIENT_PERMISSIONS`) and 403 (the project has no access to the model) are `Auth`; 402 (`ASR_PAYMENT_REQUIRED`) and 429 are `Quota`, with `retry-after`; 413 is `InputTooLarge`; 400 and 404 are `InvalidRequest`; 422 (`ASR_UNPROCESSABLE_ENTITY`, the upload was cut short) and any other are `Upstream`. The message is `err_msg` of a body shaped `{"err_code", "err_msg", "request_id"}`, else `message` of the other documented shape `{"category", "message", "details", "request_id"}`, with the key removed, else `HTTP <status>`.

- [ ] **Step 1: Write failing tests** against hand-written answers on a replay server: the query, the header names and the raw body for each detail and with and without a language and a prompt; a prompt of three terms gives three `keyterm` pairs; each answer field above; each error status; Hard cases 4, 5 and 7; a credential echoed in `err_msg` comes back as `[redacted]`.
- [ ] **Step 2:** Implement. Keep each file under the limit: building the query, reading the answer and mapping errors are separate files.
- [ ] **Step 3:** Full check list. Commit `feat(providers): Deepgram speech to text`.

### Task 4: Deepgram speech

**Files:** create `deepgram/tts.rs`, `deepgram/voices.rs`, `deepgram/tests/tts.rs`

**Produces:** `impl TtsProvider for Deepgram`.

- `synthesize` sends `POST {base}/speak?model=<model>-<voice>&encoding=...` with `{"text": ...}`, the format as in Decision 9, and `speed` when it is set and not 1.0. A voice not in the table for the model is refused before sending, as the routing code expects.
- The answer must be audio of the asked type: a JSON answer with status 200 is `InvalidResponse`. 413 is `InputTooLarge` (Deepgram's limit is 2,000 characters per request). The 2,000-character limit is stated at https://developers.deepgram.com/reference/text-to-speech/speak-request; Deepgram also answers 413 for a body over 2 MB, and 400 for empty text (https://developers.deepgram.com/docs/errors).
- `voices("aura-2")` returns the table: id `thalia-en`, name `Thalia`, languages `["en"]`. Any other model returns an empty list.

- [ ] **Step 1: Write failing tests:** the query for each format and for PCM at 16000 and 24000 Hz; speed sent, 1.0 not sent, 0.5 refused with nothing sent; the voice table has unique ids and every id ends in a language code the model lists; the model and voice are joined as Deepgram expects; `language` and `instructions` are listed as ignored.
- [ ] **Step 2:** Implement. Write the voice table from Deepgram's voices page, read on the day, with the date in a comment.
- [ ] **Step 3:** Full check list. Commit `feat(providers): Deepgram speech`.

### Task 5: Deepgram live tests, recordings, manifest and page

**Files:**
- Create: `deepgram/live.rs`, `deepgram/scrub.rs`, `deepgram/provider.toml`, `deepgram/recordings/`, `docs/providers/deepgram.md`
- Modify: `crates/speakmux-providers/src/registry.rs` (kind `deepgram`, fixed address), `registry_tests.rs`, `PROVIDERS.md`

- [ ] **Step 1: Write `live.rs`**, one `live_<section>_<key>` per capability, as Groq's are: key from `DEEPGRAM_API_KEY`, calls through a capture server, saved when `SPEAKMUX_RECORD=1`. Clips: `en-weather.wav` (plain, English hint, no hint for detection), `hi-weather.wav` (Hindi hint and detection), `gu-weather.wav` (Gujarati hint; Nova-3 lists `gu` and `gu-IN`, https://developers.deepgram.com/docs/models-languages-overview), `en-names.wav` with the prompt `Deshmukh` (one term, so the field holds the prompt as sent), `en-long.wav` for timings. Speech: one short English sentence in WAV, PCM, MP3 and Opus, and with a speed of 1.25. Errors: a wrong key (`error_auth`), a model that does not exist (`error_bad_request`); `error_quota` built from Deepgram's documented 429.
- [ ] **Step 2: Write `scrub.rs`** with `recording_check`: replace `metadata.request_id`, `metadata.sha256`, the `id` of each `results.utterances` entry and `request_id` of an error body; refuse what cannot be cleaned. Speech answers are audio and are searched as Groq's are.
- [ ] **Step 3: Run the live tests** with recording on, one at a time. Open each recording and confirm it holds no key, id or email. Add the test that checks every recording on each run.
- [ ] **Step 4: Write `tests.rs`** with `provider_conformance!` calls in modules, as Groq does: `stt` with `language_field: Some("language")` and `prompt_field: Some("keyterm")`, `tts` with `speed_field: Some("speed")` and the PCM rate the live call used.
- [ ] **Step 5: Write the manifest.** `auth = "token"`. Every capability that passed live is `partial`, "Recorded and live checks pass; awaiting the run through the gateway." `stt.confidence` and `stt.language_detect` are `partial` if the live answers carried them. `tts.format_*` that Deepgram refused are `unsupported` with its message. `max_clip`, `chunking`, `multi_credential`, `outbound_proxy`, `passthrough` and `cost_estimate` are `planned`. Models: `nova-3` (languages from Deepgram's list, read on the day; `max_bytes` left to the gateway's own limit, with a comment that Deepgram takes up to 2 GB) and `aura-2` (`languages` en, es, de, fr, nl, it, ja; `max_chars = 2000`; output formats as observed). Group `free`, badge `Signup credit`. Prices with `as_of`.
- [ ] **Step 6: Register the kind.** The registry test that builds every kind and holds its sides and manifest passes.
- [ ] **Step 7: Write `docs/providers/deepgram.md`:** how to get a key, the models, how a voice is named (Decision 4), what happens without a language (Decision 5), how a prompt is split, the 2,000-character limit, `mip_opt_out`, what is not supported, the last live run, and the terms that forbid resale (record 0003).
- [ ] **Step 8:** Full check list, `cargo xtask gen-providers`. `check-manifests` prints `3 manifests ok`. Commit `feat(providers): Deepgram, verified against recorded and live answers`.

### Task 6: Gemini speech to text

**Files:** create `crates/speakmux-providers/src/gemini/mod.rs`, `stt.rs`, `interaction.rs`, `error.rs`, `tests.rs`, `tests/stt.rs`, `tests/errors.rs`

**Produces:** `pub const BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta";`, `pub struct Gemini`, `provider`, `provider_at`, `impl SttProvider for Gemini`.

Request, from https://ai.google.dev/gemini-api/docs/transcribe and https://ai.google.dev/api/interactions-api (the field names are to verify on the live run): `POST {base}/interactions` with `x-goog-api-key`, and

```json
{"model": "gemini-3.5-transcribe", "store": false,
 "input": [{"type": "audio", "data": "<base64>", "mime_type": "audio/wav"}],
 "generation_config": {"transcription_config": {"language_codes": ["hi"], "custom_vocabulary": ["Deshmukh"]}}}
```

`SttDetail::Words` adds `"mode": {"type": "verbatim", "timestamp_granularities": ["word"]}` to `transcription_config`, as the transcription page shows; the API reference lists `timestamp_granularities` beside `mode` instead, and the live run decides. `SttDetail::Segments` is refused before sending (Decision 9). The audio part takes `data` (base64) in place of `uri`, and these MIME types: `audio/wav`, `audio/mp3`, `audio/aiff`, `audio/aac`, `audio/ogg`, `audio/flac`, `audio/mpeg`, `audio/m4a`, `audio/l16`, `audio/opus`, `audio/alaw`, `audio/mulaw`, `audio/webm`. `language_codes` holds BCP-47 tags; the transcription page lists region tags (`hi-IN`, `gu-IN`, `en-US`, `en-IN`) for its 85 or more locales, and an empty or missing list means the language is detected. Whether a bare `hi` is taken is to verify on the live run; the code sent is the request's, unchanged, unless the live call shows otherwise. `custom_vocabulary` takes up to 1,000 terms (about 100 work best) and cannot be combined with word timings or speaker labels; nor can the `smart` mode. A request is at most one hour of audio, 30 minutes with word timings.

Answer: an interaction `{"id": "interactions/...", "status": "completed", "steps": [{"id", "type": "model_output", "content": [{"type": "text", "text", "annotations": [...]}]}]}`; the text of the `model_output` steps, joined; words from the `word_info` annotations (`text`, `start_offset`, `end_offset`, `speaker`), with the offsets read from the `"0.100s"` form. `status` is one of `in_progress`, `requires_action`, `completed`, `failed`, `cancelled`, `incomplete`, `requires_continuation`. Neither page documents a detected language or a confidence in the answer, so none is read; the live answer may still show one.

Errors, from https://ai.google.dev/gemini-api/docs/api-errors: the Interactions shape, `{"error": {"code": "<snake_case>", "message"}}`. 401 (`authentication`), 403 (`permission_denied`) and a 400 whose body names `API_KEY_INVALID` (the legacy form, Hard case 1) are `Auth`; 402 (`payment_required`) and 429 (`rate_limit_exceeded`, `quota_exceeded`, `too_many_requests`) are `Quota`, with the wait from `retry-after` when present; 413 is `InputTooLarge`; other 400 (`invalid_request`, `failed_precondition`, `parameter_unknown`), 404 (`not_found`, `model_not_found`) and 422 are `InvalidRequest`; the rest (500 `api_error`, 503 `service_unavailable`, 504 `deadline_exceeded`) is `Upstream`.

- [ ] **Step 1: Write failing tests** on a replay server: the JSON body for each detail, with and without a language and a prompt; a prompt with word timings refused with nothing sent; the clip decodes back to the same bytes; offsets read and a malformed offset is `InvalidResponse`; Hard cases 1, 2, 5, 6 and 7; the key is never in the URL.
- [ ] **Step 2:** Implement. Build the JSON with `serde` structs written to a buffer, base64-encoding the clip once into it.
- [ ] **Step 3:** Full check list. Commit `feat(providers): Gemini speech to text`.

### Task 7: Gemini speech

**Files:** create `gemini/tts.rs`, `gemini/voices.rs`, `gemini/tests/tts.rs`

**Produces:** `impl TtsProvider for Gemini`.

Request: `{"model", "store": false, "input": [{"type": "user_input", "content": [{"type": "text", "text": ..., "annotations": [{"type": "speech_metadata", "style": <instructions>}]}]}], "response_format": {"type": "audio", "mime_type": "audio/wav" | "audio/l16", "sample_rate": <rate>}, "generation_config": {"speech_config": [{"voice": "Kore"}]}}`, from the REST example of https://ai.google.dev/gemini-api/docs/speech-generation; the API reference names the voice field `structured_speech_config`, and the live run decides. The audio is the base64 `data` of the last `audio` content of the `model_output` steps. A WAV answer is RIFF, 24 kHz, mono, 16-bit little-endian PCM; `audio/l16` is the same PCM with no header. The page shows 24000, 16000 and 8000 Hz for `sample_rate` and gives no full list; `audio/mulaw` and `audio/alaw` also exist. The page states no limit on the text. Voices: Zephyr, Puck, Charon, Kore, Fenrir, Leda, Orus, Aoede, Callirrhoe, Autonoe, Enceladus, Iapetus, Umbriel, Algieba, Despina, Erinome, Algenib, Rasalgethi, Laomedeia, Achernar, Alnilam, Schedar, Gacrux, Pulcherrima, Achird, Zubenelgenubi, Sadachbia, Sadaltager, Sulafat, Vindemiatrix.

- [ ] **Step 1: Write failing tests:** the body for WAV and for PCM at 24000 and 16000 Hz; the annotation only when instructions are set; `language` listed as ignored; a speed other than 1.0 and MP3 and Opus refused with nothing sent; a WAV answer is returned as WAV, and a PCM answer with a WAV header, or the other way round, is `InvalidResponse`; Hard cases 2 and 3; the 30 voices have unique ids and are returned for both models.
- [ ] **Step 2:** Implement. **Step 3:** Full check list. Commit `feat(providers): Gemini speech`.

### Task 8: Gemini live tests, recordings, manifest and page

**Files:** create `gemini/live.rs`, `gemini/scrub.rs`, `gemini/provider.toml`, `gemini/recordings/`, `docs/providers/gemini.md`; modify `registry.rs`, `registry_tests.rs`, `PROVIDERS.md`

- [ ] **Step 1: Write `live.rs`**, as for Deepgram, with the key from `GEMINI_API_KEY`. Speech to text: the English, Hindi and Gujarati weather clips, plain and with a hint; `en-names.wav` with the prompt `Deshmukh`; `en-long.wav` with word timings. Speech: one English, one Hindi and one Gujarati sentence on both models, in WAV and PCM. Errors as for Deepgram; `error_quota` from Google's documented 429.
- [ ] **Step 2: Write `scrub.rs`:** replace the interaction `id`; refuse what cannot be cleaned. A speech answer is JSON holding base64 WAV: decode it and search its WAV chunks as Groq's audio is searched.
- [ ] **Step 3:** Run the live tests with recording on and read every recording. Keep the sentences short: a base64 WAV answer is about a third larger than the audio.
- [ ] **Step 4: Write `tests.rs`** with `provider_conformance!`: `language_field: Some("generation_config.transcription_config.language_codes[]")`, `prompt_field: Some("generation_config.transcription_config.custom_vocabulary[]")`; `unsupported: [stt.verbose, tts.speed, tts.format_mp3, tts.format_opus]`.
- [ ] **Step 5: Write the manifest.** `auth = "header-key"`. Statuses as for Deepgram; `stt.language_detect` and `stt.confidence` `planned` unless the live answer carries them. Models: the three of Decision 3. Languages: the codes Google lists for each, read on the day. `max_bytes` for the transcription model: Google's audio page gives 20 MB per request and its file input page 100 MB per payload (https://ai.google.dev/gemini-api/docs/audio, https://ai.google.dev/gemini-api/docs/file-input-methods); take the smaller, less a quarter for base64 and room for the JSON around it, with a comment. `max_chars` for the speech models: Google states no limit, so none, with a comment. No `price` (Decision 9). Group `free`, badge `Free tier`.
- [ ] **Step 6:** Register the kind `gemini` with a fixed address.
- [ ] **Step 7: Write `docs/providers/gemini.md`:** how to get a key in AI Studio, the free tier and what Google may do with its data (Decision 8), the models, voices, that the language is found from the text, instructions as a style, what is not supported, the last live run.
- [ ] **Step 8:** Full check list, `cargo xtask gen-providers`. `check-manifests` prints `4 manifests ok`. Commit `feat(providers): Gemini, verified against recorded and live answers`.

### Task 9: End to end, offline and live

**Files:**
- Create: `crates/speakmux-server/tests/server_deepgram_end_to_end.rs`, `server_gemini_end_to_end.rs`
- Create: `scripts/e2e/deepgram.toml`, `scripts/e2e/gemini.toml`, `scripts/e2e/checks_deepgram.py`, `scripts/e2e/checks_gemini.py`
- Modify: `scripts/e2e/openai_sdk.py` (a `--provider` choice: `groq`, the default, `deepgram` or `gemini`; shared helpers stay in it), `scripts/e2e/README.md`

- [ ] **Step 1: Offline**, over HTTP, with each adapter built by `provider_at` against replay servers, as `server_voices_end_to_end.rs` does for Groq: a transcription with a language, a voice alias that speaks through Deepgram's `aura-2`, and for Gemini, Hindi and Gujarati text found from the script and spoken by a Gemini chain. Each file stays under the size limit.
- [ ] **Step 2: Live run scripts.** Deepgram: transcription in English, Hindi and Gujarati with hints, detection on the English and Hindi clips, the prompt, timings, speech in each format, speed, an alias, a rejected key falling back, a voice not in the table refused without a call. Gemini: transcription in three languages, the prompt, word timings, verbose refused without a call, speech in English, Hindi and Gujarati through one alias and chains for each language, PCM, instructions accepted, a speed refused. Both stop at the first rate-limit answer and print one `PASS` or `FAIL` line per check and no key.
- [ ] **Step 3:** Run every check of the Groq script again; it still passes offline.
- [ ] **Step 4:** Full check list. Commit `test: Deepgram and Gemini end to end`.
- [ ] **Step 5:** The maintainer makes the live runs. Capabilities that passed both the live tests and the run become `done` with the date, and each model that answered gets `live_verified`. Commit `feat(providers): mark what the live runs of Deepgram and Gemini proved`.

### Task 10: Documentation

**Files:** `docs/configuration.md` (the `kind` values and their base URLs), `docs/api.md` (Deepgram voice ids, refusals by provider), `docs/design.md` (built so far), `docs/contributing/add-a-provider.md` (Deepgram as the example of an adapter with code of its own, the shared modules), `testdata/audio/README.md` (which clips each provider uses), `README.md`, `CHANGELOG.md`

- [ ] Document what was built, held to the code by the page tests. The README's status names three providers and drops the line that no provider speaks Hindi or Gujarati, if the Gemini run passed. Record at the top of this plan what was built differently from it. Commit `docs: Deepgram and Gemini`.
