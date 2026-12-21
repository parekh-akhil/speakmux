# 0010. The Gnani adapter, and prices beyond a flat rate

## Status

Accepted, 2026-12-21.

This record adds to [record 0002](0002-provider-manifests.md): a price in a
manifest may be in tokens, may change on a set day, may have a minimum billed
length and an add-on for a prompt (point 2). It adds a setting for the rupee
rate (point 3), a token count to speech answers (point 4), and a rating on the
Speak page (point 9). It narrows design section 5.8: an opt-in store of request
text and audio leaves v1 (point 10). The rest of records 0002 to 0009 stands.
The plan that builds this record is
[stage 6a](../plans/2026-12-21-m6a-gnani-and-prices.md).

## Context

Milestone 5 of the design was joined into milestone 4, which built the
playgrounds, the usage log and cost estimates. Four price rules did not fit the
one flat rate a manifest could hold:

- Google prices Gemini's speech per million tokens, with different rates for
  audio and text, in and out. Every Gemini answer carries the token counts.
- Gemini's speech prices double on 2027-01-01.
- Deepgram charges more for key terms, and Groq bills a request under 10
  seconds as 10 seconds.
- Gnani, the first provider of milestone 6, prices in rupees, while the usage
  log sums dollars.

Gnani's Vachana API offers speech to text and speech in ten Indian languages,
Hindi and Gujarati among them, with a 5,000-credit (₹5,000) signup offer, the
largest free way in for those languages in the research file. It takes a clip
as a multipart form and its key in an `X-API-Key-ID` header, allows 30 seconds
of audio a request and one request a second, and returns no word timings.

## Decision

### 1. Gnani: REST only, key in `X-API-Key-ID`

- Speech to text is `POST https://api.vachana.ai/stt/v3`, multipart, with
  `format=transcribe`, so numbers, dates and money come back written.
- Speech is `POST https://api.vachana.ai/api/v1/tts/inference`, JSON; the
  answer is the audio itself.
- The manifest has `auth = "header-key"`; the header is named in code.
- Streaming, the batch API, voice cloning and Gnani's LLM are out.
- The models are `prisma-v3.0` and `prisma-v2.5` for speech to text, and
  `timbre-v3.0` and `timbre-v2.5` for speech.
- A clip over 30 seconds is refused before sending when it is WAV, and
  Gnani's refusal of a longer clip of another format is read as too large, so
  a chain moves on either way.
- On `prisma-v3.0`, a prompt becomes `keyterms`, split as record 0008 point 6
  splits it. `prisma-v2.5` refuses a prompt before sending.
- The voice table of `timbre-v3.0` lists the 34 voices of Gnani's speech page;
  a live test speaks with each, and any Gnani refuses is dropped.
- A key is tested on Services by a transcription request with no audio: 401
  means rejected, 422 means it works. Nothing is transcribed. Gnani lists no
  models; the four are the same for every key.

### 2. Richer prices in the manifest

A model's `price` keeps `amount`, `unit`, `as_of` and `source`, and may add:

- `unit = "usd_per_million_tokens"` with a `tokens` table of rates per million
  tokens for `audio_in`, `text_in`, `audio_out` and `text_out`, in place of
  `amount`.
- `min_billed_seconds`: a request shorter than this is priced at this length.
- `prompt_addon`: a rate per audio hour, in the price's currency, added when a
  request has a prompt.

A model may also list `price_changes`, later prices that each start on their
`from` day. An estimate uses the price in force on the day, in UTC, that the
request arrived. The check of manifests refuses two prices from the same day.

### 3. Rupees, converted at a rate the owner sets

A price in rupees is converted to dollars at `[prices] inr_per_usd`, a setting
with a dated default, which the owner can change on the settings page. The
usage log stays in one currency, so its totals still add up; each row keeps
the rate it was converted at.

### 4. Token counts on speech answers

A transcript and synthesized speech may carry the token counts the provider
reported. The Gemini adapter fills them from the answer's `usage`; chunked
speech adds the counts of its pieces. An estimate prices the counts when there
are any, and otherwise Google's 25 audio tokens a second, and the row says
which. The provider traits do not change.

### 5. Gemini's prices

The three Gemini models get the prices of Google's pricing page of
2026-12-21, with the rise of 2027-01-01 as a price change.

### 6. Deepgram and Groq

Deepgram's Nova-3 is priced at its pre-recorded rate, with key terms as a
prompt add-on. Groq's two Whisper models have a 10-second minimum.
Deepgram's multilingual price is not modelled: the gateway never asks for the
multilingual model.

### 7. Old rows

A request already in the usage log keeps the estimate it was given.

### 8. What a Gnani live run sends

The owner's Gnani account and key, from `GNANI_API_KEY`; about seventy calls,
one at a time with a pause, for about ₹4 of the credit; and about twenty more
through the gateway. Request ids are replaced in recordings.

### 9. A rating on Speak

Each Speak result can be rated 1 to 5. A rating is kept in the browser only,
with the provider, model, voice and day, never the text or audio; Speak shows
each voice's average beside it.

### 10. No store of request text and audio in v1

The usage log keeps no text and no audio. An opt-in store is a later idea,
not part of v1.

## Consequences

- Gemini, Deepgram, Groq and Gnani all have estimates, and the 2027 rise needs
  no release.
- The manifest schema grows; every new field is optional, so old manifests
  read as before.
- A Gnani estimate is only as good as the rupee rate the owner keeps.
- Gnani serves only clips up to 30 seconds and returns no word timings or
  segments; a chain that needs them should name another provider.
- Two clients sending to Gnani at once can get a 429 for the second, which
  moves its chain on.
- Ratings stay on one browser and are lost with its storage.
