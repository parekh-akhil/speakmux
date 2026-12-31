# Known issues

Limits of speakmux that we know about and have not fixed yet. Each entry
says what you see, why it happens and what a fix would need.

If you run into one of these, open an issue with the bug report form and name
the entry, so we know it matters to someone. If you would like to fix one, say
so in the issue first, then read [CONTRIBUTING.md](CONTRIBUTING.md). A fix
removes its entry from this file in the same pull request.

## Gemini cannot give segment timings

**What you see.** A transcription that asks for segment timings is refused by
the `gemini` provider with `400` and the code `unsupported_capability`. That
includes a request that asks for word and segment timings together:

```sh
curl http://127.0.0.1:8080/v1/audio/transcriptions \
  -H "Authorization: Bearer $SPEAKMUX_GATEWAY_KEY" \
  -F file=@clip.wav \
  -F model=gemini/gemini-3.5-transcribe \
  -F response_format=verbose_json \
  -F "timestamp_granularities[]=word" \
  -F "timestamp_granularities[]=segment"
```

In a chain, the gateway moves on to the next target, so a chain with another
provider after Gemini still answers. A request to Gemini alone, or a chain
where Gemini is the last target left, gets the error. Word timings alone
(`timestamp_granularities[]=word` only) and plain transcriptions work.

**Why.** Google's transcription API gives the text and, when asked, the start
and end of each word. It has no segments: no sentences or phrases with their
own times. The OpenAI format that speakmux answers in has a `segments` list,
and clients that ask for it expect it to be filled. Rather than answer with
an empty list, the Gemini adapter refuses, so a chain can pass the request to
a provider that has segments.

**What a fix would need.** One of these:

- Build segments from Gemini's word timings in the adapter
  (`crates/speakmux-providers/src/gemini/transcript.rs`): group the words into
  segments, for example at sentence punctuation or at a pause longer than a
  set gap, and give each segment the text of its words, the start of its first
  word and the end of its last. The fields of a segment that only Whisper
  models give (`tokens`, `avg_logprob` and the like) stay empty. The rule for
  where a segment ends should be documented on the provider page, since other
  providers cut segments differently.
- Or, if Google adds segments to its API, ask for them and read them.

Either way, the request then needs word timings from Google, so it cannot be
combined with a `prompt` of key terms (Google refuses custom vocabulary
together with word timings). The fix should update the `verbose` entry of
`crates/speakmux-providers/src/gemini/provider.toml`, the refusal in
`gemini/stt.rs`, its tests, `docs/providers/gemini.md` and `PROVIDERS.md`
(`cargo xtask gen-providers`).

## Gnani takes clips of at most 30 seconds

**What you see.** A transcription of a WAV clip longer than 30 seconds is
refused for the `gnani` targets with `413` and the code `input_too_large`,
before Gnani is called. A clip in another format reaches Gnani, which refuses
it, and the client gets the same code. In a chain the gateway moves on to the
next target.

**Why.** Gnani's REST endpoint, `POST /stt/v3`, takes at most 30 seconds of
audio a request. The gateway cannot split a clip, so it passes the limit on.

**What a fix would need.** One of these:

- Split a long clip at pauses, send the pieces one at a time (Gnani allows one
  request a second and one at a time), and join their text, as the gateway
  already joins pieces of speech. Where to cut and how to join belongs in the
  gateway, not the adapter, so any provider with a clip limit can use it.
- Or use Gnani's batch API, which takes longer audio, answers later and needs
  polling, which the gateway does not do yet.

## Gnani gives no timings, segments or confidence

**What you see.** A transcription that asks for `verbose_json`, with word or
segment timings or with none, is refused by the `gnani` targets with `400`
and the code `unsupported_capability`. In a chain the gateway moves on to the
next target. A plain transcription works, but the language Gnani found does
not reach the client, since only `verbose_json` carries a language.

**Why.** Gnani's REST endpoint answers with the text and the language it
found, and nothing else: no word or segment timings, no confidence and no
duration. Rather than answer with empty lists, the adapter refuses, so a
chain can pass the request to a provider that has them.

**What a fix would need.** Gnani's batch API returns segments with times. A
fix would use it for a request with `verbose_json`, which needs the polling
of the batch fix above. Word timings would stay refused, since neither of
Gnani's APIs documents them.

## Gnani allows one request at a time

**What you see.** Two requests to the same Gnani key within a second, or at
the same time, get a `429` for the second; the client gets `provider_quota`,
or the next target of a chain answers.

**Why.** Gnani allows one request a second and one at a time on a key
(its limits page, read on 2026-12-21). The gateway does not pace requests
for a provider.

**What a fix would need.** A queue per credential in the gateway that holds a
request until the one before has ended and its second is over, with a bound
on how long a request may wait, set per provider kind. Until then, give a
gateway that serves several clients more than one Gnani key
(`credentials = [...]` of the entry), or put another target after Gnani.

## Sarvam takes clips of at most 30 seconds

**What you see.** A transcription of a WAV clip longer than 30 seconds is
refused for the `sarvam` targets with `413` and the code `input_too_large`,
before Sarvam is called, and a chain moves on to its next target. A clip in
another format reaches Sarvam, which refuses it: the client gets `400` and
`invalid_request`, and the chain stops there.

**Why.** Sarvam's REST endpoint, `POST /speech-to-text`, takes at most 30
seconds of audio a request. The gateway knows the length of a WAV clip only.
Sarvam's documentation gives one error code for every bad request, so the
adapter cannot tell a clip that is too long from a wrong field.

**What a fix would need.** For the chain, Sarvam's real answer to a long clip,
which nobody has recorded yet: if its message says what is wrong, the adapter
(`crates/speakmux-providers/src/sarvam/error.rs`) can report
`input_too_large`. Until then, send WAV, or put Sarvam after a provider that
takes longer clips. For longer clips, the split at pauses described under
Gnani above, or Sarvam's batch API, which needs polling.

## Deepgram's bill has not been read from Deepgram itself yet

**What you see.** A Deepgram request shows "not read yet" for a few minutes,
then the cost Deepgram billed. If Deepgram's answers differ from what the
adapter expects, the bill stays unknown after 30 minutes and Usage counts the
estimate.

**Why.** The reading follows Deepgram's documentation and the answers of its
request log as its documentation and a published client describe them
(`response.details.usd`, read on 2026-12-21). No live run has yet checked the
`dg-request-id` header of a speech answer, the shape of a real answer of the
request log, or how long Deepgram takes to record a request.

**What a fix would need.** A run of the two live tests
`live_billed_cost_of_a_transcription` and `live_billed_cost_of_speech` (see
[docs/providers/deepgram.md](docs/providers/deepgram.md#run-the-live-tests))
with a key that may read usage, and a change to the adapter if they fail. A
passing run removes this entry.

## OpenAI gives no timings or segments

**What you see.** A transcription with `verbose_json`, with word or segment
timings or with none, is refused by the `openai` targets with `400` and the
code `unsupported_capability`, before OpenAI is called. In a chain the gateway
moves on to the next target. A plain transcription works, but the language
OpenAI found does not reach the client, because only `verbose_json` carries
it.

**Why.** `gpt-transcribe`, the one OpenAI model speakmux lists, answers in
`json` only. OpenAI's reference says `timestamp_granularities[]` is for
`whisper-1` only, and `whisper-1` shuts down on 2027-02-26.

**What a fix would need.** OpenAI documents no timings for `gpt-transcribe`.
Until it does, put Groq or Deepgram after OpenAI in a chain that needs them.

## OpenAI has no speech

**What you see.** A speech chain that names an `openai` target is refused
when the gateway starts, and by `speakmux check-config`: the `openai` kind
has no `tts` side.

**Why.** OpenAI shuts its speech endpoint, `POST /v1/audio/speech`, and its
three models down on 2027-01-06. The successor OpenAI names,
`gpt-realtime-2.1-mini`, works only on its Realtime API, a WebSocket session.

**What a fix would need.** An adapter for OpenAI's Realtime API that sends the
text, asks for audio only and joins the PCM it streams back, with a check that
the model read the text as written rather than answering it. It needs a
WebSocket client, a new dependency.

## A phrase over 30 seconds can lose words where two sessions meet

**What you see.** A live transcription goes on when a provider's session breaks
or gets close to its limit. When someone has then been speaking for more than
30 seconds without a pause, a few words may be missing from that phrase.

**Why.** The gateway keeps the audio of the phrase that is being said, so that
the next session hears it again, but at most 30 seconds of it. Of the part
before, it has the words the provider had already settled, and no provider says
for all of them which audio they belong to.

**What a fix would need.** Keeping more audio, which costs memory for each
session and is paid for twice, or finding the overlap of the two texts.
