# speakmux Stage 6a (Gnani, and the prices left from milestone 5) Implementation Plan

## Outcome: what differs from this plan

The plan below is kept as it was written. These things were built differently:

- The rupee rate is `inr_per_usd` of `[usage]`, beside the other settings of the usage log, not of
  a new `[prices]` table.
- The end-to-end tests fall back from Groq to Gnani, and from Gnani to Groq on a 429, not to
  Deepgram: the Groq server of the tests already answers both ways. A clip over 30 seconds is
  refused before any call, which the tests check without a second target.
- `verbose_json` with no granularity asks for segments, which Gnani does not have, so the
  adapter refuses it as it refuses words; the language Gnani found does not reach a client in the
  answer. `KNOWN_ISSUES.md` says so.
- The live-run checks pause 1.2 seconds, not 1.1, to stay clear of Gnani's limit with the
  gateway's own time added; the live tests of the adapter pause 1.1 seconds.
- Gnani's terms are its end-user licence, `https://www.gnani.ai/legal/eula`, linked from its site's
  footer; keys come from `https://app.gnani.ai/voice`.

**Goal:** Two things in one stage, at the owner's request of 2026-12-21. First, the cost estimates
milestone 5 left open: Gemini's prices (per million tokens), Deepgram's and Groq's rules beyond a
flat rate, prices that change on a set date, and prices in rupees. Second, Gnani's Vachana API as
a provider for speech to text and text to speech, through the same traits as Groq, Deepgram and
Gemini, verified against recorded answers, live calls and a live run through the gateway, and
priced with the first part. Gnani is the first adapter of milestone 6 (design section 9) because it
has the largest free credit for Hindi and Gujarati in the research file, and every one of its
voices and models covers both languages. The stage also settles the two design items milestone 5
never planned and brings design section 9 up to date.

**Architecture:** The price of a model in a manifest becomes richer: a currency, a unit that may be
tokens, a minimum billed length, an add-on for a prompt, and a list of prices with the day each
starts. `speakmux-core` gains these in the manifest types and one function that turns what a
request used into an estimate in dollars. A speech answer may carry the token counts the provider
reported, so a token price is estimated from what was billed rather than guessed. `speakmux-providers`
gains one adapter, `gnani`, in its own folder with a manifest, recordings, voice tables, live tests
and conformance tests, built from the shared pieces milestone 3 made (`upstream.rs`,
`key_terms.rs`, `recording_check.rs`); the Gemini adapter reads the token counts it now ignores.
The provider traits do not change; if the adapter cannot be written without changing them, stop and
report it. The web page gains Gnani wherever it names Deepgram and Gemini, and says how an estimate
was made.

**Tech Stack:** Rust, reqwest (its `multipart` feature is already on), serde_json; wiremock for
tests; the OpenAI Python SDK for the live run. No new dependency.

**Spec:** `docs/design.md` sections 5.2, 5.8, 6, 7 and 9, decision records 0002, 0003, 0004, 0008
and 0009, and decision record 0010, which Task 1 writes from the section "Decisions" below.

**Depends on:** main at `dd0f47b` (stage 4h, pull request #20, merged).

## What is left of milestone 5

Read on main at `dd0f47b` on 2026-12-21, with the providers' pricing pages read the same day.

- **Gemini.** No Gemini model has a price, because the manifest has no unit for tokens, and the
  adapter ignores the `usage` block that every Gemini answer carries (the recordings of
  2026-12-20 show `input_tokens_by_modality` and `output_tokens_by_modality`, audio and text
  apart). Google's pricing page (https://ai.google.dev/gemini-api/docs/pricing, which now sends to
  aistudio.google.com/docs/pricing) lists all three of speakmux's models, which an earlier read
  had not found:
  - `gemini-3.5-transcribe`: $2.00 per million audio tokens in, $12.00 per million text tokens
    out. The page calls it previous-generation and recommends `gemini-transcribe-1` ($1.25 and
    $7.50).
  - `gemini-3.8-flash-tts`: $0.50 per million text tokens in and $9.00 per million audio tokens
    out until 2026-12-31; $1.00 and $18.00 from 2027-01-01.
  - `gemini-3.8-flash-lite-tts`: $0.50 and $6.00 until 2026-12-31; $1.00 and $12.00 from
    2027-01-01.
  - Audio counts 25 tokens a second; a minute of transcript about 175 text tokens. The free tier
    is free, and Google uses what is sent to improve its products.
- **Deepgram.** The manifest's $0.288 an hour ($0.0048 a minute) is the streaming price; the
  pricing page gives pre-recorded Nova-3 monolingual as $0.0043 a minute ($0.258 an hour), which
  is what speakmux sends, so today's estimates are about 12% high. Key terms cost $0.0013 a
  minute more, not modelled. The multilingual price ($0.0052 a minute pre-recorded) is for the
  Nova-3 Multilingual model, which speakmux never asks for (it sends one `language` or
  `detect_language=true`); whether detection is billed as multilingual is to compare with a bill.
- **Groq.** Its speech-to-text page says a request under 10 seconds is billed as 10 seconds; not
  modelled.
- **Two design items with no plan.** Section 5.8 promises a 1 to 5 rating on Speak results,
  saved locally, and "audio and text are not stored unless the user turns that on". Neither is
  built; stage 4 kept storing out of scope.
- **Hindi and Gujarati page text.** Waits on the owner's translations; not in this stage.
- **Design section 9** still calls milestone 3 "in progress" and says nothing of milestone 6.

## What Gnani offers, as its documentation states it

Read on 2026-12-21 from docs.gnani.ai: the introduction, quick start, speech to text (REST and
batch), text to speech (REST), available voices, capability matrix, error reference, limits and
billing, Indian languages and the changelog. What only a live call can show is marked "to verify on
the live run".

- **Address and key.** Every path is under `https://api.vachana.ai`; the key goes in the header
  `X-API-Key-ID` on every request. Keys are made in Gnani's dashboard (app.gnani.ai/voice). The
  quick start says nothing of phone checks, KYC or a card; that is for the owner to see at sign-up.
- **Free credit and prices.** 5,000 credits (one credit is ₹1) once per account; the page does not
  say whether they expire. Speech to text costs ₹20 an hour of audio; speech costs ₹18 per 10,000
  characters (₹1,800 per million), audio tags included; both before GST. The page states no
  minimum billed length and no rounding.
- **Rate limits.** 1 request a second on the free and pay-as-you-go plans; the error examples also
  show one active request at a time. A 429 carries `RATE_LIMITED` and no `Retry-After` header.
- **Speech to text, REST.** `POST /stt/v3`, multipart: `audio_file` (WAV, MP3, OGG, FLAC, AAC or
  M4A, at most 30 seconds, turned into 16 kHz mono by Gnani), `language_code`, `model`
  (`prisma-v3.0`; without it, `prisma-v2.5`), `format` (`verbatim`, `transcribe` with written
  numbers, dates and money, and on v3.0 `codemix` and `transliterate`), and on v3.0 `keyterms` (up
  to 200 terms), `topic` and `previous_text`. v2.5 takes one language and `bias_list` (up to 100
  single words of letters). v3.0 takes `indic-auto` or one to four codes, as a hint, and answers
  with `detected_language_code`. The answer is JSON: `success`, `request_id`, `transcript`,
  `model`, `detected_language_code`, and `truncated` when the transcript was cut at a token limit.
  There are no word timings, no segments and no confidence on the REST endpoint.
- **Speech to text, batch.** Jobs with polling, up to 4 hours a file, with segment times and
  speakers. Gujarati and Punjabi may not be offered there (the page's table and note disagree).
- **Text to speech, REST.** `POST /api/v1/tts/inference`, JSON: `text` (at most 2,048 characters),
  `model` (`timbre-v3.0` or `timbre-v2.5`), `voice` (case-sensitive, from that model's list),
  `language`, `speed` (v3.0: 0.8 to 1.2, with 0.8, 1.0 and 1.2 named as supported; v2.5: 0.85 to
  1.15) and `audio_config` (`sample_rate` 8000, 16000, 22050, 24000, 44100 or 48000, 48000 by
  default; `container` `wav`, `raw`, `mp3`, `ogg`, `mulaw` or `alaw`; `encoding`, with `oggopus`
  for Opus). The answer is the audio itself, with a matching `Content-Type`.
- **Voices.** `timbre-v3.0`: every voice speaks all ten languages. The speech page and the
  changelog of 2026-10-14 say 34 voices and the speech page names them; the voices page lists 13,
  with genders. `timbre-v2.5`: 42 voices, each with a preferred language (Falak and Veera for
  Gujarati, Poorvi for Hinglish); another language works at lower quality. A voice of the other
  model is answered with 400.
- **Languages.** `bn-IN`, `en-IN`, `gu-IN`, `hi-IN`, `kn-IN`, `ml-IN`, `mr-IN`, `pa-IN`, `ta-IN`,
  `te-IN`; speech also takes `auto` and `hi-en` (Hinglish, which the capability matrix gives to
  v2.5 only). The pages do not say whether a bare `hi` is taken.
- **Errors.** Six body shapes. The gateway in front of the models answers 401 `MISSING_API_KEY` or
  `INVALID_API_KEY`, 402 for no credit (body not documented), 403 `SCOPE_NOT_ALLOWED` and 429
  `RATE_LIMITED`, as `{"detail": {"error_code", "message", "status_code"}}`. Speech to text answers
  400 with `{"success": false, "error": {"type", "message"}}` (types such as
  `MAX_AUDIO_DURATION_EXCEEDED`, `UNSUPPORTED_AUDIO_FORMAT`, `MODEL_UNSUPPORTED_LANGUAGE`), 422
  with `{"detail": [...]}`, 500, 503, and 504 `UPSTREAM_TIMEOUT`. Speech answers
  `{"success": false, "message", "status_code"}`. The speech-to-text page names a 403 `FORBIDDEN`
  "check the key, organisation status or credits", which the error reference does not list.
- **No list of models.** No documented call lists the models or voices a key may use, and no call
  is documented as free.

## Decisions

Points marked **(owner)** set the scope, pick a wire form, change the design or touch the cost of a
live run. Each has a suggested answer and the reason for it. Decisions 1 to 9 are about Gnani,
10 to 15 about prices and the design items.

### 1. Gnani: REST only, key in `X-API-Key-ID` **(owner)**

- Speech to text: `POST https://api.vachana.ai/stt/v3`, multipart. Speech:
  `POST https://api.vachana.ai/api/v1/tts/inference`, JSON. Manifest `auth = "header-key"`, the
  header named in code, as for Gemini.
- Streaming (WebSocket and SSE), the batch API, voice cloning and the LLM are out.
- **Suggested: yes.** It is the clip-in, text-out form the gateway serves for every provider.

### 2. Gnani's models **(owner)**

- **Suggested:** all four, `prisma-v3.0` and `prisma-v2.5`, `timbre-v3.0` and `timbre-v2.5`, with
  v3.0 first in examples and in the sample settings. v3.0 detects the language, takes key terms and
  speaks all ten languages in every voice. v2.5 is still Gnani's default for speech to text and
  has the Gujarati voices Falak and Veera and Hinglish.
- Or: v3.0 only. Half the voice table and fewer live calls, but no Hinglish voice.

### 3. How a Gnani transcript is written **(owner)**

- **Suggested:** `format=transcribe`, so numbers, dates and money come back written ("₹500", not
  "five hundred rupees"), as Deepgram's `smart_format` gives them.
- Or: `verbatim`, the words as spoken. `codemix` (English words kept in Latin letters inside Hindi
  or Gujarati) and `transliterate` are not offered in this stage.

### 4. Clips longer than 30 seconds **(owner)**

- **Suggested:** refused, and the chain moves on. Both models get `max_clip_seconds = 30`, so the
  gateway refuses a longer WAV clip before sending it; for other formats, Gnani's 400
  `MAX_AUDIO_DURATION_EXCEEDED` is read as `InputTooLarge`, which moves a chain on too.
  `KNOWN_ISSUES.md` records the limit.
- Or: split a longer WAV clip into 30-second pieces and join the text (words cut at the seams).
- Or: send longer clips to the batch API (jobs, polling every 10 seconds, segment times, maybe no
  Gujarati). Better as a stage of its own.

### 5. A prompt to Gnani **(owner)**

- **Suggested:** on `prisma-v3.0` a prompt becomes `keyterms`, split by `key_terms.rs` as for
  Deepgram and Gemini. On `prisma-v2.5`, `stt.prompt` is `unsupported` and refused before sending,
  because `bias_list` takes only single words of letters and drops a bad list without saying so.
- Or: send the prompt as `previous_text` (the text before this clip), as LiteLLM does.

### 6. The voices of `timbre-v3.0` **(owner)**

- Gnani's pages disagree: 34 voices on the speech page and in the changelog, 13 on the voices page.
- **Suggested:** list the 34 in the voice table; the live test speaks one short line with each,
  one call a second (34 calls, about 1,400 characters, about ₹2.50 of the credit); any voice
  Gnani refuses is dropped, and the manifest note says which page was right. Genders are recorded
  for the 13 the voices page gives.
- Or: list only the 13 that have genders.

### 7. Testing a Gnani key on Services **(owner)**

- Stage 4h tests a key with a call that costs nothing. Gnani documents none.
- **Suggested:** send `POST /stt/v3` with no audio. Gnani's gateway checks the key before the
  model, so 401 means the key is rejected, and 422 (a missing field) means it works. Nothing is
  transcribed, so nothing should be billed; both are to verify on the live run, and if either is
  not so, the test becomes "not offered". The models are a fixed list, the same for every key.
- Or: no key test for Gnani ("not offered"), or a one-character speech request (costs about
  ₹0.002 each time).

### 8. Prices in rupees **(owner)**

- The manifest already has `inr_per_audio_hour` and `inr_per_million_chars`, but the usage log sums
  dollars and an INR price gives no estimate, so Usage would say "no price listed".
- **Suggested:** record Gnani's rupee prices, and add one setting, `[prices] inr_per_usd`, with a
  dated default from the Reserve Bank of India's reference rate on the day of the build. Estimates
  are converted to dollars; Usage and Activity say "converted at ₹X a dollar". The owner can change
  the rate on the settings page. The usage log keeps one currency, so totals still add up.
- Or: record the rupee prices with no estimate.
- Or: show every estimate in rupees as well as dollars (a second column in the usage log and on
  every page that shows a cost; larger).

### 9. What a Gnani live run sends, and on which account **(owner)**

- The owner's Gnani account and key (`GNANI_API_KEY`), on his PC, as for Deepgram and Gemini.
- The live tests make about 70 calls (the 34 voices of Decision 6 among them), one at a time with a
  1.1-second pause, for about ₹4 of the 5,000-credit. The gateway run makes about 20 more. Request
  ids are replaced in recordings before saving.
- **Suggested: yes.**

### 10. Gemini's prices from the tokens Google counted **(owner)**

- **Suggested:** the manifest takes token prices per modality and direction (audio in, text in,
  text out, audio out). A speech answer gains an optional count of the tokens the provider
  reported; the Gemini adapter fills it from the answer's `usage`, and the estimate prices those
  counts. When an answer has no `usage`, the estimate falls back to Google's 25 audio tokens a
  second and says so. The three models get the prices above.
- Or: estimate from the audio length alone (25 tokens a second, and about 175 text tokens a minute
  for a transcript), with no change to the answer types; less exact for transcripts.

### 11. Prices that change on a set day **(owner)**

- Gemini's speech prices double on 2027-01-01, ten days after this plan.
- **Suggested:** a model may list several prices, each with the day it starts (`from`); an
  estimate uses the price in force on the day of the request, so a request on 2027-01-01 is priced
  at the new rate without a release. The check of manifests refuses two prices from the same day.
- Or: one price per model, changed by hand in a release in January.

### 12. Deepgram and Groq rules **(owner)**

- **Suggested:**
  - Deepgram Nova-3 at the pre-recorded price, $0.258 an hour (now $0.288, the streaming price).
  - A price may carry an add-on per audio hour for a request with a prompt: Deepgram's key terms,
    $0.078 an hour.
  - A price may carry a minimum billed length: Groq's two Whisper models, 10 seconds.
  - Deepgram's multilingual price is not modelled, because speakmux never asks for the
    multilingual model; the note says detection is priced as monolingual until a bill shows
    otherwise.
- Or: only correct Deepgram's rate, and leave the add-on and the minimum as notes.

### 13. A 1 to 5 rating on Speak results **(owner)**

- Design section 5.8 promises it; nothing is built.
- **Suggested:** build it. Each result on Speak gets five stars; a rating is kept in the browser
  only, with the provider, model, voice and day, never the text or audio, and Speak shows each
  voice's average rating beside it in the voice list. It helps compare voices, which is what the
  page is for. Small: page and browser tests only, no change to the gateway.
- Or: take it out of the design.

### 14. Keeping request text and audio **(owner)**

- Section 5.8 says "audio and text are not stored unless the user turns that on"; nothing can turn
  it on.
- **Suggested:** move it out of v1. The design keeps "not stored" as the rule and lists an opt-in
  store as a later idea, because it adds disk use, a delete flow and a privacy notice, and nothing
  in v1 needs it.
- Or: build the opt-in now (a setting, a folder of clips and text with a limit in days, a delete
  button, and replay on Activity): a stage of its own.

### 15. Design section 9 brought up to date

- Milestone 3 marked done with its live runs of 2026-12-20, stage 4h added to milestone 4, and
  milestone 6 shown as started with this stage. Section 5.8 follows Decisions 13 and 14, and
  section 7 the new price fields. Not an owner choice; listed so it is not missed.

### 16. Smaller choices, decided here

- **Language codes for Gnani.** A bare code gets `-IN` (`hi` → `hi-IN`, `en` → `en-IN`); `hi-en`
  passes unchanged for speech. With no language, `prisma-v3.0` gets `indic-auto` and the detected
  language comes back; `prisma-v2.5` needs one, so it refuses before sending with
  `UnsupportedCapability` and a chain moves on. Speech with no language sends `auto`.
- **Gnani formats.** WAV and PCM are asked for at 24000 Hz, as Deepgram and Gemini give them
  (Gnani's 48000 Hz default makes files twice as large); PCM at another of Gnani's six rates is
  sent as asked, any other rate refused. MP3 at 128k; Opus as `container=ogg`,
  `encoding=oggopus`. µ-law and A-law are not offered. Clip formats sent: WAV, MP3, OGG, FLAC,
  AAC, M4A; raw PCM and WebM are refused before sending.
- **Gnani speed.** 1.0 is not sent; `timbre-v3.0` takes 0.8 to 1.2 and `timbre-v2.5` 0.85 to
  1.15; anything else is refused before sending.
- **Gnani errors.** 401 and 403 are `Auth` (403 is a key that may not use this service); 402 and
  429 are `Quota`, with no wait unless a `retry-after` header appears;
  `MAX_AUDIO_DURATION_EXCEEDED` is `InputTooLarge`; `UNSUPPORTED_AUDIO_FORMAT` and
  `AUDIO_CONVERSION_ERROR` are `UnsupportedFormat`; `INVALID_LANGUAGE_CODE` and
  `MODEL_UNSUPPORTED_LANGUAGE` are `UnsupportedLanguage`; other 400s and 422 are
  `InvalidRequest`; 500, 503, 504 and anything else are `Upstream`. The message is read from
  whichever of the six shapes arrives.
- **A cut Gnani transcript.** An answer with `truncated: true` is `Upstream`, so a chain moves on
  rather than returning half a transcript as whole.
- **Gnani speech limit.** `max_chars = 2048`; the gateway's chunking splits longer text, and its
  pieces go one after another, so the one-at-a-time limit holds for a single request.
- **GST.** Gnani's prices are before GST, and estimates are too; the provider page says so.
- **Old rows.** Requests already in the usage log keep the estimate they were given; the new rules
  apply from the release on.

### Not in this plan

- `gemini-transcribe-1`, the transcription model Google now recommends (cheaper than
  `gemini-3.5-transcribe`); a later change to the Gemini adapter's models.
- Hindi and Gujarati page text, which waits on the owner's translations.
- Gnani streaming, the batch API, diarization, voice cloning, audio tags, `codemix` and
  `transliterate`, µ-law and A-law, several language hints at once.
- A limit on how many requests the gateway sends Gnani at once. Two clients at the same moment can
  get a 429 for the second, which moves its chain on; `KNOWN_ISSUES.md` records it.
- Comparing any estimate with a provider's invoice.

## Global Constraints

- Every constraint of the earlier plans holds: Apache-2.0; no `unwrap`, `expect`, `panic!`,
  `todo!()`, `unimplemented!()` or `dbg!` outside tests and the test kit; `missing_docs` denied;
  files under about 400 lines and functions under about 50; LF line endings; conventional commits;
  no attribution lines in commits or pull requests.
- No secret leaves an adapter: a key, a provider's error text, a request body, audio or text never
  appears in an HTTP answer, a header or a log line of the gateway, except as
  `log_provider_messages` allows. A rating holds no text and no audio.
- Tests run without a key and without the network. Live tests are `#[ignore]`, named `live_...`,
  read `GNANI_API_KEY`, and run one at a time with a pause between calls.
- A recording is a real answer from the owner's account, except a rate-limit or no-credit answer,
  which is built from Gnani's documented shape and says so in its `note`. The Gemini recordings
  already saved are not changed; the replay tests read their `usage` as it stands.
- Every price has its page and the day it was read; a price that starts later has its `from` day.

## Hard cases

1. A Gnani 200 with `success: false`: `Upstream`, never an empty transcript. (Task 4)
2. A Gnani 200 with an empty transcript (silence, or a clip under 0.1 s): a success with empty
   text. (Task 4)
3. A Gnani 200 with `truncated: true`: `Upstream`. (Task 4)
4. A Gnani speech answer that is not a WAV file when WAV was asked, or JSON where audio was
   expected: `InvalidResponse` with a fixed message. (Task 5)
5. A voice of `timbre-v2.5` asked of `timbre-v3.0`: refused before sending by the voice table.
   (Task 5)
6. A Gnani 402 with a body in none of the six shapes: `Quota` with a fixed message. (Task 6)
7. A 429 during chunked speech: `Quota`, and the chain moves on with the whole text. (Task 6)
8. Chunked Gemini speech: the token counts of every piece are added before pricing. (Task 3)
9. A Gemini answer whose `usage` cannot be read: the 25-tokens-a-second fallback, and the row says
   the estimate was made from the length. (Task 3)
10. A request made at 23:59 on 2026-12-31 in UTC and answered after midnight: priced by the day it
    arrived, in UTC. (Task 2)
11. An exchange rate of 0 or below: refused when the settings are checked; the old rate stays.
    (Task 2)

---

### Task 1: Decision record 0010

`docs/adr/0010-gnani-and-prices.md` from the decisions above as approved; `docs/adr/README.md`
lists it.

### Task 2: Richer prices

Manifest types and validation for currency, token units per modality, `from` days, a minimum
billed length and a prompt add-on; one estimate function in `speakmux-core` used by
`usage.rs`; the `[prices] inr_per_usd` setting with its dated default, on the settings page with
Undo; Usage and Activity say how an estimate was made. Hard cases 10 and 11. `check-manifests`,
`gen-providers` and `gen-api` updated.

### Task 3: Prices for Gemini, Deepgram and Groq

The optional token counts on speech answers; the Gemini adapter reads `usage`, adding the counts of
chunked pieces; the three Gemini models get their dated prices; Deepgram's pre-recorded rate and
key-term add-on; Groq's 10-second minimum. Replay tests against the saved Gemini recordings; hard
cases 8 and 9; manifest notes and `cost_estimate` statuses.

### Task 4: Gnani speech to text

The `gnani` folder with `mod.rs`, `stt.rs`, `error.rs` and `provider.toml`; the registry kind
`gnani` (speech to text only until Task 5). Multipart request, language mapping, `format`,
`keyterms` on v3.0, the 30-second limit, the answer read with hard cases 1 to 3. Tests against
local servers with answers written from Gnani's documented shapes. `check-manifests` and
`PROVIDERS.md` regenerated.

### Task 5: Gnani speech

`tts.rs` and `voices.rs` (34 and 42 voices, with genders and preferred languages where Gnani gives
them); the kind serves both sides. `audio_config` per format, speed ranges per model, hard cases 4
and 5. Rupee prices for all four models.

### Task 6: Gnani errors and the key test

The six error shapes and the mapping of Decision 16; hard cases 6 and 7. `check_key` as Decision 7
chose; the models a fixed list in `registry_models.rs`.

### Task 7: Gnani live tests, scrubber, recordings and manifest

`live.rs` with one `live_` test per capability for each model, the 34-voice test, and the key-test
checks of Decision 7; `scrub.rs` for request ids; the recording check. Written and run offline;
the owner's run with `SPEAKMUX_RECORD=1` saves the recordings, then `provider_conformance!` tests
replay them and the statuses move to `done`.

### Task 8: The web page

Gnani in `names.ts`, its colour token, Services (key test, models), Routes (voices with genders
and preferred languages, the language switches), Speak and Listen. The rating of Decision 13 if
approved. Page and browser tests.

### Task 9: End to end, offline and live

`server_gnani_end_to_end.rs` against local servers, including a chain that falls back from Gnani
to Deepgram on a clip over 30 seconds and on a 429, and an estimate in rupees converted to
dollars. `scripts/e2e/gnani.toml` and `checks_gnani.py` for the owner's gateway run with
`openai_sdk.py --pause 1.1`.

### Task 10: Documentation

`docs/providers/gnani.md`; `KNOWN_ISSUES.md` (30-second clips, no word timings or segments, one
request at a time); `docs/configuration.md` (the kind, its address, the price fields and
`[prices]`); `docs/api.md` (what Gnani does with each field); `docs/dashboard.md` (how estimates
are made, and the rating); README's provider list; design sections 5.8, 7 and 9 as Decision 15
says; `PROVIDERS.md` regenerated.
