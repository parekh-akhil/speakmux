# speakmux Milestone 3 (Deepgram and Gemini) Implementation Plan

**Goal:** Two providers whose wire formats are not OpenAI's, Deepgram and the Gemini API, each serving speech to text and text to speech through the same traits as Groq, verified against recorded answers, live calls and a live run through the gateway. With Gemini, the gateway speaks Hindi and Gujarati for the first time.

**Architecture:** `speakmux-providers` gains two adapters with code of their own, `deepgram` and `gemini`, each in its own folder with a manifest, recordings, a voice table, live tests and conformance tests. The pieces the OpenAI-compatible adapter already has for any HTTP provider (turning a failed send into an error, reading `retry-after`, removing a key from a message, the checks that keep an account id out of a recording) move to shared file modules, so three adapters use one copy. The registry gains two kinds with fixed addresses. `speakmux-core` changes only where a decision below says so. The traits do not change: if an adapter cannot be written without changing them, stop and report it, because that is what this milestone is meant to find out.

**Tech Stack:** Rust, reqwest, serde_json, base64 (Decision 7); wiremock for tests; the OpenAI Python SDK for the live run.

**Spec:** `docs/design.md` sections 5.2, 6, 7 and 9 (milestone 3), decision records 0002, 0003 and 0004, and decision record 0008, which Task 1 writes from the section "Decisions" below.

**Depends on:** the pull request of milestone 2d merged.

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

- Deepgram: the signup credit (about $200, no card, per `docs/research/providers-2026-12.md`; to verify). One live run is about twenty short calls, a few cents of credit (to verify against the pricing page on the day). The adapter does not send `mip_opt_out`. Deepgram's own page says opting out of its Model Improvement Program can change the price; the provider page explains the field, and a switch for it is left to a later milestone.
- Gemini: the free tier. The research file says data sent on the free tier may be used by Google to improve its products (to verify on Google's terms and pricing pages on the day). The live tests and the live run send only the clips in `testdata/audio/` and fixed sentences, which are public in this repository already.
- Keys come from `DEEPGRAM_API_KEY` and `GEMINI_API_KEY` only. Live tests are ignored tests and the live run is a script started by hand; CI runs neither.

**Recommended: yes to all four points.** Nothing private leaves the machine, the cost is cents, and the default of each provider is kept until a user can choose.

### 9. Smaller choices, decided here

- **Voices are fixed in code.** Deepgram's Aura-2 voices (about 90, in seven languages, https://developers.deepgram.com/docs/tts-models) and Gemini's 30 prebuilt voices are tables in each adapter, read from the docs on the day, as Groq's are. `voices()` makes no call, so `serve` calls no provider at start. Gemini's voices carry no language, because the model finds the language from the text.
- **Speech formats.** Deepgram: WAV as `encoding=linear16&container=wav`, PCM as `encoding=linear16&container=none&sample_rate=<rate>`, MP3 as `encoding=mp3`, Opus as `encoding=opus` (Ogg), FLAC as `encoding=flac`; every other format is refused. Gemini: WAV (`audio/wav`, its default) and PCM (`audio/l16`, with `sample_rate`); MP3 and Opus are `unsupported`.
- **Speed.** Deepgram has `speed` from 0.7 to 1.5; a speed outside it is refused before it is sent. Gemini has none: `tts.speed` is `unsupported`, and a speed other than 1.0 is refused, as for Groq.
- **Language of speech.** Deepgram's language is the voice's, and Gemini finds it from the text, so neither is sent `language`; the speech lists it as ignored. The gateway's language check against the model's `languages` still applies.
- **Instructions.** Gemini sends them as the `style` of a `speech_metadata` annotation (to verify that a style in words is what the field takes). Deepgram ignores them and says so.
- **Segments.** Deepgram's `utterances=true` gives the segments of `verbose_json`. Gemini documents word timings and no segments, so its `stt.verbose` is `unsupported`.
- **Formatting.** Deepgram is sent `smart_format=true` on every request, so its text has punctuation and figures like Whisper's (to verify that it costs nothing extra).
- **Prices.** Deepgram's are per audio hour and per million characters, units the schema has. Gemini's speech price is per million audio tokens, which the schema has no unit for: the models get no `price` field, and a comment gives the price and its date. The unit is decided with cost estimates, in milestone 5. Gemini's speech prices double on 2027-01-01 per the research file (to verify).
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
- Facts below marked "to verify" were read from the provider's docs on 2026-12-18 or from the research file. Confirm each against the provider's current docs before coding, and against the live API in Tasks 5 and 8. Write what differs in the manifest notes and at the top of this plan.

## Hard cases

1. Gemini answers a wrong key with status 400 and the reason `API_KEY_INVALID` in its error details, not 401 (to verify). The adapter returns `Auth`, not `InvalidRequest`, so the chain sets the key aside. (Task 6)
2. Gemini answers 200 with an interaction whose `status` is not `completed`, or with no audio or text step: `Upstream` or `InvalidResponse`, never an empty transcript or empty audio. (Tasks 6, 7)
3. Base64 that does not decode, or a Gemini speech answer that is not a WAV file when WAV was asked: `InvalidResponse` with a fixed message that holds nothing of the body. (Task 7)
4. Deepgram 200 with no channel or no alternative: `InvalidResponse`. A clip of silence with an empty transcript is a success with empty text. (Task 3)
5. A 429 from Gemini carries its wait in a `RetryInfo` detail (`"retryDelay": "34s"`) rather than a header (to verify): it becomes `retry_after`; a malformed one gives `None`. A Deepgram 429 reads `retry-after` as Groq's does. (Tasks 3, 6)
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

Answer mapping (to verify against a live answer): text from `results.channels[0].alternatives[0].transcript`; `confidence` from the same alternative; `words` from its `words` (`start`, `end`, `punctuated_word` when present, else `word`); `segments` from `results.utterances`; `duration_seconds` from `metadata.duration`; `language` from `results.channels[0].detected_language`, else the language sent.

Error mapping: 401 and 403 are `Auth`; 402 and 429 are `Quota`, with `retry-after`; 413 is `InputTooLarge`; 400, 404 and 422 are `InvalidRequest`; any other is `Upstream`. The message is `err_msg` of a body shaped `{"err_code", "err_msg", "request_id"}` (to verify), with the key removed, else `HTTP <status>`.

- [ ] **Step 1: Write failing tests** against hand-written answers on a replay server: the query, the header names and the raw body for each detail and with and without a language and a prompt; a prompt of three terms gives three `keyterm` pairs; each answer field above; each error status; Hard cases 4, 5 and 7; a credential echoed in `err_msg` comes back as `[redacted]`.
- [ ] **Step 2:** Implement. Keep each file under the limit: building the query, reading the answer and mapping errors are separate files.
- [ ] **Step 3:** Full check list. Commit `feat(providers): Deepgram speech to text`.

### Task 4: Deepgram speech

**Files:** create `deepgram/tts.rs`, `deepgram/voices.rs`, `deepgram/tests/tts.rs`

**Produces:** `impl TtsProvider for Deepgram`.

- `synthesize` sends `POST {base}/speak?model=<model>-<voice>&encoding=...` with `{"text": ...}`, the format as in Decision 9, and `speed` when it is set and not 1.0. A voice not in the table for the model is refused before sending, as the routing code expects.
- The answer must be audio of the asked type: a JSON answer with status 200 is `InvalidResponse`. 413 is `InputTooLarge` (Deepgram's limit is 2,000 characters per request).
- `voices("aura-2")` returns the table: id `thalia-en`, name `Thalia`, languages `["en"]`. Any other model returns an empty list.

- [ ] **Step 1: Write failing tests:** the query for each format and for PCM at 16000 and 24000 Hz; speed sent, 1.0 not sent, 0.5 refused with nothing sent; the voice table has unique ids and every id ends in a language code the model lists; the model and voice are joined as Deepgram expects; `language` and `instructions` are listed as ignored.
- [ ] **Step 2:** Implement. Write the voice table from Deepgram's voices page, read on the day, with the date in a comment.
- [ ] **Step 3:** Full check list. Commit `feat(providers): Deepgram speech`.

### Task 5: Deepgram live tests, recordings, manifest and page

**Files:**
- Create: `deepgram/live.rs`, `deepgram/scrub.rs`, `deepgram/provider.toml`, `deepgram/recordings/`, `docs/providers/deepgram.md`
- Modify: `crates/speakmux-providers/src/registry.rs` (kind `deepgram`, fixed address), `registry_tests.rs`, `PROVIDERS.md`

- [ ] **Step 1: Write `live.rs`**, one `live_<section>_<key>` per capability, as Groq's are: key from `DEEPGRAM_API_KEY`, calls through a capture server, saved when `SPEAKMUX_RECORD=1`. Clips: `en-weather.wav` (plain, English hint, no hint for detection), `hi-weather.wav` (Hindi hint and detection), `gu-weather.wav` (Gujarati hint; to verify that Nova-3 takes `gu`), `en-names.wav` with the prompt `Deshmukh` (one term, so the field holds the prompt as sent), `en-long.wav` for timings. Speech: one short English sentence in WAV, PCM, MP3 and Opus, and with a speed of 1.25. Errors: a wrong key (`error_auth`), a model that does not exist (`error_bad_request`); `error_quota` built from Deepgram's documented 429.
- [ ] **Step 2: Write `scrub.rs`** with `recording_check`: replace `metadata.request_id`, `metadata.sha256` and `request_id` of an error body; refuse what cannot be cleaned. Speech answers are audio and are searched as Groq's are.
- [ ] **Step 3: Run the live tests** with recording on, one at a time. Open each recording and confirm it holds no key, id or email. Add the test that checks every recording on each run.
- [ ] **Step 4: Write `tests.rs`** with `provider_conformance!` calls in modules, as Groq does: `stt` with `language_field: Some("language")` and `prompt_field: Some("keyterm")`, `tts` with `speed_field: Some("speed")` and the PCM rate the live call used.
- [ ] **Step 5: Write the manifest.** `auth = "token"`. Every capability that passed live is `partial`, "Recorded and live checks pass; awaiting the run through the gateway." `stt.confidence` and `stt.language_detect` are `partial` if the live answers carried them. `tts.format_*` that Deepgram refused are `unsupported` with its message. `max_clip`, `chunking`, `multi_credential`, `outbound_proxy`, `passthrough` and `cost_estimate` are `planned`. Models: `nova-3` (languages from Deepgram's list, read on the day; `max_bytes` left to the gateway's own limit, with a comment that Deepgram takes up to 2 GB) and `aura-2` (`languages` en, es, de, fr, nl, it, ja; `max_chars = 2000`; output formats as observed). Group `free`, badge `Signup credit`. Prices with `as_of`.
- [ ] **Step 6: Register the kind.** The registry test that builds every kind and holds its sides and manifest passes.
- [ ] **Step 7: Write `docs/providers/deepgram.md`:** how to get a key, the models, how a voice is named (Decision 4), what happens without a language (Decision 5), how a prompt is split, the 2,000-character limit, `mip_opt_out`, what is not supported, the last live run, and the terms that forbid resale (record 0003).
- [ ] **Step 8:** Full check list, `cargo xtask gen-providers`. `check-manifests` prints `3 manifests ok`. Commit `feat(providers): Deepgram, verified against recorded and live answers`.

### Task 6: Gemini speech to text

**Files:** create `crates/speakmux-providers/src/gemini/mod.rs`, `stt.rs`, `interaction.rs`, `error.rs`, `tests.rs`, `tests/stt.rs`, `tests/errors.rs`

**Produces:** `pub const BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta";`, `pub struct Gemini`, `provider`, `provider_at`, `impl SttProvider for Gemini`.

Request (to verify field by field): `POST {base}/interactions` with `x-goog-api-key`, and

```json
{"model": "gemini-3.5-transcribe", "store": false,
 "input": [{"type": "audio", "data": "<base64>", "mime_type": "audio/wav"}],
 "generation_config": {"transcription_config": {"language_codes": ["hi"], "custom_vocabulary": ["Deshmukh"]}}}
```

`SttDetail::Words` adds `"mode": {"type": "verbatim", "timestamp_granularities": ["word"]}`. `SttDetail::Segments` is refused before sending (Decision 9). Whether `language_codes` takes `hi` or needs `hi-IN` is to verify; the code sent is the request's, unchanged, unless the live call shows otherwise.

Answer: the text of the `model_output` steps, joined; words from the `word_info` annotations, with `start_offset` and `end_offset` read from the `"0.100s"` form. No language and no confidence are reported (to verify).

Errors: Google's shape, `{"error": {"code", "message", "status", "details"}}`. 401, 403 and a 400 whose details hold `API_KEY_INVALID` are `Auth`; 429 (`RESOURCE_EXHAUSTED`) is `Quota`, with the wait from `retry-after` or from a `RetryInfo` detail; 413 is `InputTooLarge`; other 400, 404 and 422 are `InvalidRequest`; the rest is `Upstream`.

- [ ] **Step 1: Write failing tests** on a replay server: the JSON body for each detail, with and without a language and a prompt; a prompt with word timings refused with nothing sent; the clip decodes back to the same bytes; offsets read and a malformed offset is `InvalidResponse`; Hard cases 1, 2, 5, 6 and 7; the key is never in the URL.
- [ ] **Step 2:** Implement. Build the JSON with `serde` structs written to a buffer, base64-encoding the clip once into it.
- [ ] **Step 3:** Full check list. Commit `feat(providers): Gemini speech to text`.

### Task 7: Gemini speech

**Files:** create `gemini/tts.rs`, `gemini/voices.rs`, `gemini/tests/tts.rs`

**Produces:** `impl TtsProvider for Gemini`.

Request: `{"model", "store": false, "input": [{"type": "user_input", "content": [{"type": "text", "text": ..., "annotations": [{"type": "speech_metadata", "style": <instructions>}]}]}], "response_format": {"type": "audio", "mime_type": "audio/wav" | "audio/l16", "sample_rate": <rate>}, "generation_config": {"speech_config": [{"voice": "Kore"}]}}`, from https://ai.google.dev/gemini-api/docs/speech-generation (to verify). The audio is the base64 `data` of the audio content of the `model_output` step.

- [ ] **Step 1: Write failing tests:** the body for WAV and for PCM at 24000 and 16000 Hz; the annotation only when instructions are set; `language` listed as ignored; a speed other than 1.0 and MP3 and Opus refused with nothing sent; a WAV answer is returned as WAV, and a PCM answer with a WAV header, or the other way round, is `InvalidResponse`; Hard cases 2 and 3; the 30 voices have unique ids and are returned for both models.
- [ ] **Step 2:** Implement. **Step 3:** Full check list. Commit `feat(providers): Gemini speech`.

### Task 8: Gemini live tests, recordings, manifest and page

**Files:** create `gemini/live.rs`, `gemini/scrub.rs`, `gemini/provider.toml`, `gemini/recordings/`, `docs/providers/gemini.md`; modify `registry.rs`, `registry_tests.rs`, `PROVIDERS.md`

- [ ] **Step 1: Write `live.rs`**, as for Deepgram, with the key from `GEMINI_API_KEY`. Speech to text: the English, Hindi and Gujarati weather clips, plain and with a hint; `en-names.wav` with the prompt `Deshmukh`; `en-long.wav` with word timings. Speech: one English, one Hindi and one Gujarati sentence on both models, in WAV and PCM. Errors as for Deepgram; `error_quota` from Google's documented 429.
- [ ] **Step 2: Write `scrub.rs`:** replace the interaction `id`; refuse what cannot be cleaned. A speech answer is JSON holding base64 WAV: decode it and search its WAV chunks as Groq's audio is searched.
- [ ] **Step 3:** Run the live tests with recording on and read every recording. Keep the sentences short: a base64 WAV answer is about a third larger than the audio.
- [ ] **Step 4: Write `tests.rs`** with `provider_conformance!`: `language_field: Some("generation_config.transcription_config.language_codes[]")`, `prompt_field: Some("generation_config.transcription_config.custom_vocabulary[]")`; `unsupported: [stt.verbose, tts.speed, tts.format_mp3, tts.format_opus]`.
- [ ] **Step 5: Write the manifest.** `auth = "header-key"`. Statuses as for Deepgram; `stt.language_detect` and `stt.confidence` `planned` unless the live answer carries them. Models: the three of Decision 3. Languages: the codes Google lists for each, read on the day. `max_bytes` for the transcription model: the inline limit Google states, less a third for base64 (to verify; if none is stated, leave it out and say so). `max_chars` for the speech models: the limit Google states, else none, with a comment. No `price` (Decision 9). Group `free`, badge `Free tier`.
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
