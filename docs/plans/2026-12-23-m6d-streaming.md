# speakmux Stage 6d (Streaming) Implementation Plan

Status: accepted, 2026-12-23. The owner took every suggested answer. Parts 1 to 6 are built;
live run B is to come, and live run A has passed for Gnani and is still to come for Deepgram and Gemini.

**Goal:** speakmux streams in both directions with the providers it already has. Speech reaches the
client while it is still being made, and a live microphone or call is transcribed while the person
is still talking, with words that appear early and are then settled. Apps use the OpenAI formats they
already know. Where a provider cannot stream, speakmux says so or does the next best thing, and never
pretends.

**Architecture:** Two additions to the provider traits, each with a default, so an adapter that does
not stream needs no change. `TtsProvider` gains a call that gives audio in pieces; its default speaks
the whole text and gives it as one piece. `SttProvider` gains a call that opens a live session; its
default refuses. The chain engine runs both with one new idea, the **commit point**: until the first
sound or the open session, retries and fallback work as today; after it, the request belongs to that
target. `POST /v1/audio/speech` streams when asked. A new WebSocket, `/v1/realtime`, takes live audio
in the format of OpenAI's Realtime transcription sessions. The usage log writes the row of a stream
when it ends, with the time to its first sound or words.

**Tech Stack:** Rust, reqwest (`Response::chunk` for streamed answers and `Response::upgrade` for
WebSockets, both in 0.13.5 with the features already on), axum's `ws` feature, and
`tokio-tungstenite` 0.29, the version axum 0.8.9 asks for, over reqwest's connection. Going through
reqwest keeps one TLS setup and, later, one proxy setting for everything. A resampler for live audio
(`rubato`, MIT or Apache-2.0, or a small filter of our own). On the page, Web Audio and the browser's
`WebSocket`; no new package.

**Spec:** `docs/design.md` sections 2, 5.1 to 5.3, 5.7, 5.8, 7 and 9; decision records 0005, 0006,
0008, 0009, 0010 and 0011; and a new decision record that Part 1 writes from "Decisions" below.

**Depends on:** main at `83fbdf2`, and pull request #26 (OpenAI transcription and billed costs), which
is open. See "Branches".

## What there is today

Read on main at `83fbdf2` and on the branch of pull request #26, 2026-12-23.

- **Nothing streams.** Design section 2 lists "Streaming and WebSocket STT or TTS, realtime voice" as
  a non-goal of v1. `docs/api.md` says the same, `stream_format: "sse"` gets 400, and `stream` in a
  transcription is ignored. Decision records 0006, 0008 and 0010 each leave it out.
- **Every adapter reads the whole answer** before it returns (`Deepgram::send` and its like), and
  `Speech` holds one `Bytes`. Deepgram's `/speak` already sends its audio in pieces; the adapter waits
  for the last one.
- **The engine** (`routing/engine/run.rs`) bounds each call by the step's deadline, for the whole
  answer. A direct `provider/model` has 30 seconds.
- **The usage row** is written when the answer is ready (`log_request`), before its body goes out.
- **The connection loop** (`listen.rs`) uses hyper's plain `serve_connection`, which cannot upgrade to
  a WebSocket. `max_connections` and `shutdown_grace_ms` count connections it serves.
- **The Listen page** records in an audio worklet already, but builds one WAV file at the end.
- **OpenAI's SDK with `stream=True`** on a transcription expects events and gets one JSON object.

## What each provider can stream

Read from each provider's own pages on 2026-12-23. The pages were read as copies; the day of each copy
is given where it is older than that. "Verify" marks what only a live call can show.

### At a glance

| Provider | Speech out | Live transcription in |
| --- | --- | --- |
| Groq | No. Its pages list no way to stream speech | No. Whisper takes finished clips only |
| Deepgram | Yes: `aura-2` over HTTP, as the audio itself | Yes: `nova-3` over WebSocket, with early words |
| Gemini | Yes: both speech models over server-sent events | Yes: `gemini-transcribe-live-1` over WebSocket, with early words |
| Gnani | Yes: both Timbre models over server-sent events | Yes: both Prisma models over WebSocket, whole phrases only, no early words |
| OpenAI | No. Its speech models shut down on 2027-01-06 | Yes: `gpt-live-transcribe` over WebSocket, with early words |
| `openai_compatible` | Depends on the server | No common format |

### Speech out

| | Deepgram `aura-2` | Gemini 3.8 Flash TTS and Flash-Lite TTS | Gnani `timbre-v3.0`, `timbre-v2.5` |
| --- | --- | --- | --- |
| Call | `POST /v1/speak`, the one used today | `POST` Interactions, with `"stream": true` | `POST /api/v1/tts/sse` |
| How audio arrives | The bytes of the audio, as they are made | `step.delta` events, base64 | `chunk` events, base64, then `complete` |
| Formats while streaming | PCM, WAV, MP3, Opus, FLAC | PCM at 24 kHz without a header by default; WAV, µ-law and A-law on request | PCM (`raw`), WAV, MP3; Opus comes as one piece at the end |
| Sample rates | 8, 16, 24, 32, 48 kHz | 24 kHz, or another by `sample_rate` | 8, 16, 22.05, 24, 44.1, 48 kHz |
| Most text | 2,000 characters | 8,192 tokens | 2,048 characters |
| At once | 15 requests a project | Not on the page | 1 request a second; the streaming page says one at a time |
| Token counts | None | In `interaction.completed`, the last event | None |
| Price | As today: $0.030 per 1,000 characters | As today, by tokens; doubles on 2027-01-01 | As today: ₹18 per 10,000 characters |
| Failure part-way | The connection ends | An `error` event | An `error` event |

- Deepgram gives its own example of about 0.28 seconds from handshake to first byte. No other
  provider gives a number. We measure it.
- Deepgram and Gnani also take *text* in pieces over a WebSocket, for speech that follows a language
  model word by word. That is a different feature; see "Not in this plan".
- Groq's speech takes at most 200 characters, so a long text is already cut into pieces.
- OpenAI's named successor for speech, `gpt-realtime-2.1-mini`, does not run on `/v1/audio/speech` and
  "may not match your source text word for word".

### Live transcription in

| | Deepgram `nova-3` | Gemini `gemini-transcribe-live-1` | Gnani `prisma-v3.0`, `prisma-v2.5` | OpenAI `gpt-live-transcribe` |
| --- | --- | --- | --- | --- |
| Address | `wss://api.deepgram.com/v1/listen` | The Live API, `BidiGenerateContent` | `wss://api.vachana.ai/stt/v3/stream` | `wss://api.openai.com/v1/realtime?intent=transcription` |
| Settings go in | The query | The first message | Headers | `session.update` |
| Audio | Many encodings; PCM at any stated rate | PCM, 8 or 16 kHz | PCM, 8, 16, 44.1 or 48 kHz, in pieces of exactly 1,024 bytes, at the speed of speech | PCM at 24 kHz only |
| Early words | `is_final: false`, may still change | `interimInputTranscription`, may still change | None: one result per phrase | `delta` |
| Settled words | `is_final: true`; `speech_final` ends a phrase | `inputTranscription` | `transcript` | `completed` |
| Finds the end of a phrase | Yes | Yes | Yes | No: the client must say |
| "That's the end" message | `Finalize` | `audioStreamEnd` | `commit` | `input_audio_buffer.commit` |
| Word times | Yes | No | No | None described |
| No language given | Detection is not offered live; `language=multi` instead | Detected | `indic-auto` on v3.0; v2.5 needs one | Detected, but not reported |
| Hindi, Gujarati | Yes, yes (verify with `multi`) | `hi-IN`, `gu-IN` | `hi-IN`, `gu-IN` | No list given (verify) |
| Terms from a prompt | `keyterm` | Up to 1,000 | Up to 200, v3.0 only | `prompt`, `keywords` |
| Longest session | None stated | 10 minutes | 15 minutes | 60 minutes |
| When no audio comes | Closed after about 12 s with no message; `KeepAlive` holds it | Not stated | Closed after 60 s; can be set to 900 | Not stated |
| At once | 150 a project | By tokens: 50,000 a minute free, 200,000 paid | 20 connections | By tokens |
| Price an hour | $0.288; $0.348 with `multi`; terms $0.078 more | About $0.38 (audio $0.23, text about $0.15); free tier | ₹20, about $0.22 | $1.02; no free tier |

- **Gemini.** The live guide (copy of 2026-11-01) still shows the older `gemini-3.5-transcribe-live`,
  which costs about $0.54 an hour. The model page of `gemini-transcribe-live-1` points to that guide,
  so the messages should be the same (verify). A Google forum thread of August 2026 reports sessions of
  the older model that stay open and stop answering, with no fix given.
- **Deepgram's prices.** The pricing page lists one rate a model in the copy read on 2026-12-23
  ($0.0048 a minute for `nova-3`, $0.0058 for its multilingual form); on 2026-12-21 it gave $0.0048 as
  the streaming rate and $0.0043 as the pre-recorded one. Part 4 reads it again.
- **Deepgram Flux** (`/v2/listen`) is a second streaming model made for voice agents, with its own
  protocol and turn detection; version 1.5 has Hindi and Gujarati, at $0.39 to $0.47 an hour. Not in
  this plan.
- **OpenAI** also streams the *answer* to a finished clip: `gpt-transcribe` with `stream=true` gives
  `transcript.text.delta` events, then `transcript.text.done`. Google's reference does not say whether
  a Gemini transcription can do this.
- **Groq's** reference has no `stream` for audio.

### Pages

| Provider | Pages |
| --- | --- |
| Groq | https://console.groq.com/docs/api-reference, https://console.groq.com/docs/text-to-speech/orpheus, https://console.groq.com/docs/changelog (2026-12-22) |
| Deepgram | https://developers.deepgram.com/reference/speech-to-text/listen-streaming, https://developers.deepgram.com/docs/understand-endpointing-interim-results, https://developers.deepgram.com/docs/audio-keep-alive (2026-12-22), https://developers.deepgram.com/docs/finalize, https://developers.deepgram.com/docs/close-stream, https://developers.deepgram.com/docs/language-detection, https://developers.deepgram.com/docs/multilingual-code-switching, https://developers.deepgram.com/docs/models-languages-overview, https://developers.deepgram.com/docs/text-to-speech-latency, https://developers.deepgram.com/docs/tts-encoding, https://developers.deepgram.com/reference/api-rate-limits, https://deepgram.com/pricing |
| Gemini | https://aistudio.google.com/docs/speech-generation (2026-10-26), https://aistudio.google.com/api-reference/interactions-api, https://aistudio.google.com/docs/models/gemini-transcribe-live-1, https://ai.google.dev/gemini-api/docs/live-api/live-transcribe (2026-11-01), https://aistudio.google.com/docs/pricing, https://aistudio.google.com/docs/rate-limits, https://discuss.ai.google.dev/t/gemini-3-5-transcribe-live-sessions-stay-connected-but-silently-stop-returning-transcripts/180230 (2026-10-21) |
| Gnani | https://docs.gnani.ai/api/STT/stt-websocket.md, https://docs.gnani.ai/api/TTS/tts-sse.md, https://docs.gnani.ai/api/TTS/tts-websocket.md, https://docs.gnani.ai/api/TTS/audio-formats.md, https://docs.gnani.ai/api/introduction/errors.md, https://docs.gnani.ai/api/STT/limits.md (2026-10-28), https://docs.gnani.ai/resources/limits-and-billing.md |
| OpenAI | https://developers.openai.com/api/docs/guides/realtime-transcription (2026-12-19), https://developers.openai.com/api/docs/guides/speech-to-text (2026-12-21), https://developers.openai.com/api/docs/models/gpt-live-transcribe (2026-12-17), https://developers.openai.com/api/docs/deprecations.md, https://developers.openai.com/api/docs/guides/realtime-conversations (2026-12-21) |

## Decisions

Points marked **(owner)** set the scope, pick a wire form or touch cost. Each has a suggested answer,
the reason, and the other way.

### 1. Streaming joins v1, before the other cloud providers **(owner)**

- **Suggested: yes.** Eight more cloud providers are planned (design section 9, milestone 6), and
  several of them stream. With the two calls in place first, each is built once with streaming in it.
  Design sections 2 and 9 change to say so.
- Or: after the first release, as the design says now. The release comes sooner, and each adapter is
  opened again later.

### 2. Speech first, then live transcription **(owner)**

- **Suggested: speech first.** It needs no WebSocket and no new endpoint, today's OpenAI clients can
  use it, and it builds what live transcription needs too: a usage row written at the end, the time to
  first sound, and health for calls that fail part-way.
- Or: live transcription first, if a voice app is waiting for it. Part 1 is needed either way.

### 3. How an app asks for streamed speech **(owner)**

- **Suggested:** the app sends OpenAI's own field, `stream_format`. `"audio"` gives the sound itself as
  it is made; `"sse"` gives OpenAI's events with base64 audio. Without the field, the answer is whole,
  as today. Nothing changes for an app that does not ask, and whole answers keep full retry and
  fallback.
- Or: stream every speech answer whenever the target can, as OpenAI does. Faster for everyone with no
  change in the app, but a provider that fails part-way then leaves cut-off audio where the chain would
  have moved on.

### 4. The live endpoint speaks OpenAI's Realtime transcription format **(owner)**

- **Suggested:** `GET /v1/realtime?intent=transcription`, a WebSocket. Apps and SDKs written for
  OpenAI's transcription sessions work by changing the base URL, as they do for the two endpoints of
  today. OpenAI's format has no message for words that may still change, so those go out as one extra
  event, `speakmux.transcript.partial`, which holds the whole phrase so far. Settled words use OpenAI's
  own events.
- Or: a smaller protocol of our own (settings in the query, raw audio in, plain JSON out). Easier to
  write a client for by hand, but no SDK speaks it.

### 5. When a provider fails part-way **(owner)**

- **Suggested:** before the first sound, or before the live session opens, retry and fall back as
  today. After that, stop and tell the client plainly. A second provider would start the sentence again
  in another voice. For live transcription, Part 8 then adds a reconnect that replays the audio of the
  unfinished phrase.
- Or: leave Part 8 out. Live sessions then end at the provider's limit: 10 minutes for Gemini, 15 for
  Gnani.

### 6. Providers that cannot stream **(owner)**

- **Suggested:**
  - Groq speech: a text over 200 characters is spoken in pieces already, so each piece goes out as soon
    as it is ready. The first sound comes after one piece. A short text comes whole. The answer says
    so in `X-Speakmux-Streamed: pieces`.
  - Live transcription on Groq: refused with `unsupported_capability`, and a chain moves on.
  - OpenAI speech stays not offered.
- Or: for live transcription, cut the microphone at pauses and send each cut to Whisper as a clip.
  Words would come a phrase late, speakmux would need its own silence detection, and Groq bills each
  short clip as 10 seconds.

### 7. Deepgram live without a language **(owner)**

- **Suggested:** send `language=multi`, because Deepgram has no live detection. It costs $0.348 an hour
  in place of $0.288, and the estimate says so. A request with a language uses the cheaper model.
- Or: refuse it, so the client must name a language.

### 8. OpenAI live transcription **(owner)**

- **Suggested:** include it, last. It costs $1.02 an hour, about 3.5 times Deepgram, but it is the
  model OpenAI's own Realtime clients name, and the format is the one we already speak by then.
- Or: leave it out until someone asks.

### 9. The live runs **(owner)**

- On the owner's PC, with his keys, at three points: after Part 2, after Part 5, and after Parts 7
  and 8. See "Live runs": about $0.60 and ₹24 in all, much of it from signup credit.
- **Suggested: yes.** Without them every streaming capability stays `planned`.

### 10. Smaller choices, decided here

- **WAV while streaming.** The length is not known at the start, so the header carries the placeholder
  `0xFFFFFFFF`, as Deepgram's and Groq's WAV files already do. The gateway writes this header itself
  and asks the provider for plain PCM.
- **Formats.** PCM and WAV stream from every provider that streams; MP3 from Deepgram and Gnani; Opus
  and FLAC from Deepgram. Any other pair is refused, and a chain moves on. A compressed format with a
  text over the target's limit is refused, as today.
- **Time limits.** The step's deadline covers the time to the first sound, or to the open session. After
  that a new limit applies, `[streaming] idle_timeout_ms` (15,000): the longest gap between two pieces
  from the provider. A stream has no total limit but `max_session_seconds`.
- **`[streaming]` settings:** `enabled` (true), `idle_timeout_ms`, `max_sessions` (20 live sessions at
  once), `max_session_seconds` (600 until Part 8, then 3,600), `client_idle_seconds` (60 with no audio
  from the client). With `enabled = false` the gateway behaves as today.
- **Health and `latency` routing.** Health hears of a stream when it is over: as answered when it ended
  well or the client left, and as a failure of the target when it broke. (Changed while building: an
  answer counted at the first sound would clear the count of failures each time, so a target that
  always breaks would never be set aside.) Times to first sound are kept apart from times of whole answers,
  so the two are never compared.
- **Usage row.** One row per stream or live session, written at the end: seconds or characters,
  `streamed`, `first_ms`, and an outcome, with two new ones: `stream_broken` (the provider failed
  part-way) and `client_closed`. No text or audio, as before.
- **Cost.** Speech is priced on all its characters, and a live session on the seconds of audio sent,
  even when the client leaves early. A manifest model may carry a separate live price. Deepgram's
  request id is kept, so its real bill can still be read (decision record 0011).
- **Browsers.** A WebSocket is a `GET` and can be opened by any web page, and it cannot carry our
  `X-Speakmux-Request` header. Both live addresses therefore refuse a handshake whose `Origin` is not
  the gateway's own. The page uses its sign-in cookie at `/admin/api/playground/realtime`. No key in a
  sub-protocol, and no CORS.
- **Audio rates.** A live client may send PCM at 24 kHz, as OpenAI's format says, or 8, 16 or 48 kHz as
  an extension. The gateway resamples only when the provider needs another rate.
- **Ends of phrases.** `turn_detection: {"type": "server_vad"}` uses the provider's own detection.
  `gpt-live-transcribe` has none, so it is refused there and a chain moves on; `null` with `commit`
  works everywhere.
- **`stream=true` on a transcription** gives OpenAI's events for every provider. From
  `gpt-transcribe` the words come as they are found; from the others, one `delta` with the whole text
  and then `done`. That is not faster, but an SDK that asked for events gets events.

### Not in this plan

- Text sent in pieces to be spoken as a language model writes it (Deepgram's and Gnani's WebSocket
  speech). It is the natural next stage for voice agents, and it reuses Parts 1 and 4.
- Voice-to-voice models, WebRTC, telephony formats (µ-law, A-law), Deepgram Flux, speaker labels.
- `gemini-transcribe-1`, which Google calls a drop-in successor of `gemini-3.5-transcribe` at about
  two thirds of the price. Small, and separate.
- Pass-through of a provider's own WebSocket (milestone 8).

## How it works

### Provider traits

```rust
/// Audio as it is made. Dropping it ends the call to the provider.
#[async_trait]
pub trait AudioSource: Send {
    /// The next piece, or `None` at the end.
    async fn next(&mut self) -> Result<Option<Bytes>, ProviderError>;
    /// The tokens the provider counted, once the audio has ended.
    fn tokens(&self) -> Option<Tokens> { None }
}

// TtsProvider: the default speaks the whole text and gives it as one piece.
async fn stream(&self, request: TtsRequest) -> Result<SpeechStream, ProviderError>;

// SttProvider: the default refuses with `UnsupportedCapability`.
async fn live(&self, request: LiveRequest) -> Result<(LiveInput, LiveEvents), ProviderError>;

pub enum LiveEvent {
    /// The phrase so far; replaces the one before it.
    Partial { text: String },
    /// Words of the phrase that will not change.
    Settled { text: String },
    /// The phrase is over.
    Phrase { text: String, start: Option<f64>, end: Option<f64>, words: Vec<Word>, language: Option<String> },
    SpeechStarted,
}
```

`SpeechStream` holds the format, the ignored fields, the provider's request ids and the
`AudioSource`. `LiveInput` takes audio, "end of phrase" and "end of audio"; it and `LiveEvents` are
two halves, because sending and reading happen at the same time.

### Speech, step by step

1. The engine picks a target as today and calls `stream`. It waits for the first piece that is not
   empty and checks it (a JSON error or an empty answer is still a failure here).
2. That is the commit point. The gateway sends the headers: `X-Speakmux-Provider`, `-Model` and
   `-Attempts` as today, `X-Speakmux-Latency-Ms` with the time to the first sound, and
   `X-Speakmux-Streamed: provider` or `pieces`.
3. Pieces go through a buffer of at most 1 MiB. When the client reads slowly the buffer fills and the
   gateway stops reading from the provider; `write_timeout_ms` closes a client that reads nothing.
4. A text over the target's limit is spoken piece by piece, one after the other, under one WAV header.
5. At the end, `audio` closes the body; `sse` sends `speech.audio.done` with the token counts. On a
   break, `audio` cuts the connection without the closing chunk, so a client library reports an
   incomplete answer and not a short but valid one; `sse` sends an `error` event.
6. When the client goes away, the body is dropped, the call to the provider ends, and the row is
   written.

### A live session, step by step

1. The key and the origin are checked before the upgrade. The client's `session.update` names the model
   (a chain or `provider/model`), language, prompt, audio rate and turn detection.
2. The engine opens a session with the first target that can. Audio that arrives meanwhile is held, at
   most 5 seconds of it. A target that cannot do live, refuses the settings or does not open in time is
   passed over.
3. The gateway answers `session.updated` with the provider and model in a `speakmux` field, since a
   WebSocket has no later headers.
4. Events out: `input_audio_buffer.speech_started` where the provider tells;
   `speakmux.transcript.partial` for words that may change;
   `conversation.item.input_audio_transcription.delta` for settled words and `.completed` for the
   phrase, with times and words in a `speakmux` field when the provider gives them.
5. While the client sends nothing, the gateway holds Deepgram open with `KeepAlive`. It splits Gnani's
   audio into pieces of 1,024 bytes at the speed of speech.
6. A provider that has been sent speech and has answered nothing for `idle_timeout_ms` counts as
   broken. Gemini's silent stall is the reason.
7. When the client closes, the gateway asks the provider to finish, waits at most 5 seconds for the
   last words, closes, and writes the row.

A WebSocket leaves hyper's connection future once it is upgraded, so it would no longer count toward
`max_connections` or be told of a shutdown. Live sessions therefore have their own counter
(`max_sessions`) and stop signal: on shutdown each finishes its phrase within `shutdown_grace_ms`.

### The web page

- **Speak:** a switch, "Play as it arrives". The result shows "First sound after 0.4 s" beside the
  total. The page plays PCM through Web Audio as events come, then builds the WAV for its player and
  the download.
- **Listen:** a third way in, "Live", beside recording and choosing a file. Words that may change are
  grey, settled words are black, and each result shows the time to its first words and the running
  cost. Up to three services can listen to the same microphone side by side.
- **Activity:** a "Streamed" or "Live" tag, the time to first sound or words, the length of a session,
  and plain words for the two new outcomes. The CSV gains both columns.
- **Services** and `PROVIDERS.md` show which models stream, from the manifests.

## Hard cases

1. The provider answers 200 and then an error before any audio: no commit, the chain moves on.
2. The provider breaks after two of five pieces: the client sees a broken answer, the row says
   `stream_broken`, and health counts a failure.
3. A chain whose first target cannot stream the format and whose second can: the second answers.
4. The second piece of a long text comes back at another sample rate than the first: a break, never
   audio at the wrong speed.
5. A UTF-8 character or a base64 block split across two network reads: the event reader waits for the
   whole event.
6. The client stops reading while the provider keeps sending: memory stays within the buffer.
7. The client leaves before the first sound: the provider call ends, and the row says `client_closed`.
8. A page of another site opens the live WebSocket, with and without `[server.auth]`: refused before
   the upgrade.
9. The client sends audio before `session.update`, half a sample, text where audio belongs, or a
   message over 1 MiB: an `error` event, and the session stays usable where OpenAI's does.
10. `commit` with no speech in it: a `completed` with empty text, once.
11. Gnani gets audio faster than it was spoken, from a file: the gateway slows it down.
12. Deepgram settles a phrase in three parts: three `delta`s and one `completed` with all of it.
13. The settings are changed on the web page during a session: the session keeps what it began with.
14. A shutdown during a session: the last phrase is finished within the grace, then the socket closes.
15. The usage queue is full when a stream ends: the row is dropped and counted, as today.

## Tests

**Offline, as the rest of the repository: no key, no network.** wiremock answers a request at once and
whole, so it cannot show a stream. The test kit gains two small local servers:

- A chunk server that sends a recorded answer in the pieces it came in, and can pause or break at a
  given piece.
- A WebSocket server that plays the provider's side of a recorded session and checks what the adapter
  sent.

A recording of a stream is a third kind beside the two files of today: `<name>.frames.jsonl`, one line
per piece with its direction, time and content. Replay ignores the times except where a test is about
time, and those use Tokio's paused clock. The scrubber searches every frame for keys and ids.

Conformance checks gain `tts.stream`, `stt.live`, `stt.live_partials` and `stt.stream`. The engine's
tests get a fake provider that streams, stalls and breaks. End-to-end tests run the gateway on a real
port with a chain that falls back before the commit point. Page tests use a fake socket, and the
browser tests the fake microphone they already have; WebKit gets a check that the page's
`connect-src 'self'` allows its own WebSocket.

### Live runs

On the owner's PC. Each has live tests with recording on, then the same through the gateway with
`scripts/e2e/openai_sdk.py`, which gains a `--stream` part.

| Run | After | What is sent | About |
| --- | --- | --- | --- |
| A. Speech | Part 2 | Per provider: a short line in each format that streams, and one text over the limit; about 3,200 characters for Deepgram, 4,000 for Gnani, 90 seconds of audio for each Gemini model; twice | Deepgram $0.19, Gemini $0.07 ($0.14 from January), Gnani ₹14 |
| B. Live | Part 5 | The ten clips of `testdata/audio` (59 seconds) sent at the speed of speech, with and without a language, a commit, a pause and a sudden close; about 3 minutes a model; twice | Deepgram $0.04, Gemini $0.04, Gnani ₹4 |
| C. OpenAI | Part 7 | As B, and three clips with `stream=true` | $0.11, from a paid balance |
| D. Long sessions | Part 8 | One session over each limit: 11 minutes for Gemini, 16 for Gnani | Gemini $0.07, Gnani ₹5 |

Estimates from the prices above, about $0.60 and ₹24 with Gemini's January prices. Deepgram and Gnani
have signup credit, and Gemini has a free tier, on which Google may use what is sent.

## Parts

Each part is one pull request, with its tests, docs and changelog. `Part 1` to `Part 3` bring streamed
speech; `Part 4` to `Part 6` bring live transcription.

### Part 1: Streamed speech in the gateway

The decision record (the next free number) and the changes to design sections 2, 5.1, 5.2, 5.8 and 9.
`AudioSource`, `SpeechStream` and the default `stream`; the engine's commit point; `stream_format` in
both forms; `[streaming]`; the usage row written at the end, with a store migration for `streamed` and
`first_ms`; the chunk server of the test kit; `tts.stream` in the manifests. At its end every provider
answers a streaming request, whole or by pieces, so Groq is finished here.

### Part 2: Deepgram, Gemini and Gnani speech

`stream` in the three adapters and one shared reader of server-sent events in `sse.rs`. Live
tests, the scrubber for events, run A, then the recordings and statuses.

Decided while building: a streamed answer over HTTP is recorded in the two files of today, since its
events are all in the body; `<name>.frames.jsonl` comes with the WebSockets of Part 4. The live tests
measure the time between pieces on calls that do not go through the capture server. Gnani's Opus,
which comes in one piece at the end, is a whole answer.

### Part 3: Streamed speech on the page

Speak plays as it arrives; Activity and the CSV show the new facts. Services marks the models whose
service sends speech while it makes it, by the `stream` line of its manifest, so none is marked until
run A is recorded. When comparing services, and for a file type other than WAV, the page asks for
whole answers.

### Part 4: The live endpoint, with Deepgram

`live` and its types; the engine's session opening; `/v1/realtime` with its events; connections that
can upgrade, the session counter and the stop signal; the origin check; the resampler; the WebSocket
server of the test kit; live prices in manifests; Deepgram's `nova-3`. The largest part. If its pull
request passes about 3,000 lines, it splits in two: the endpoint with a fake provider, then Deepgram.

As built: the recording of a WebSocket (`<name>.frames.jsonl`), its replay and the conformance checks of
`stt.live` move to Part 5, because only live run B gives something to record. Until then the tests of
Deepgram's sessions run against a WebSocket server of the test kit, and `stt.live` stays `planned`.

### Part 5: Gemini and Gnani live

`gemini-transcribe-live-1`, `prisma-v3.0` and `prisma-v2.5`; the check for a silent provider; run B.

As built: run B is three clips of `testdata/audio` for each provider straight, and through the gateway
`scripts/e2e/live.py`, a script of its own that needs no package, with a commit, a pause, no language, a
sudden close and a fallback: about 55 seconds of audio a provider. Both speech-to-text models of Gemini
are in its manifest, one marked as taking no clips and the other as taking no live audio, and the
gateway refuses a mix-up before it calls Google.

### Part 6: Live on the Listen page

The Live tab, side by side, with costs; `/admin/api/playground/realtime`; Activity's rows for sessions.

As built: Live is a choice at the top of Listen, beside a recording. The page brings the microphone down
to 16 kHz itself and sends pieces of 100 milliseconds. It offers what an adapter can open, not what a
manifest calls `done`, so that live run B can be done from the page too.

### Part 7: OpenAI live, and events for finished clips

`gpt-live-transcribe`; `stream=true` on `POST /v1/audio/transcriptions` for every provider, with real
events from `gpt-transcribe`; run C.

### Part 8: Long sessions

The gateway keeps the audio since the last settled phrase, at most 30 seconds of it. Near a provider's
limit it opens the next session at a pause and carries on; after a break it opens one with the same
target or the next in the chain and replays that audio. `max_session_seconds` rises to 3,600. Run D.

## Branches

Every part starts from main once the parts it needs are merged, with a branch named for what it does.

| Part | Branch | Starts from main after |
| --- | --- | --- |
| 1 | `streamed-speech` | #26 |
| 2 | `streamed-speech-providers` | Part 1 |
| 3 | `streamed-speech-page` | Part 2 |
| 4 | `live-transcription` | Part 1 |
| 5 | `live-gemini-and-gnani` | Part 4 |
| 6 | `live-listen-page` | Part 5 |
| 7 | `openai-live` | Part 4 |
| 8 | `long-live-sessions` | Part 5 |

- **#26 first.** It takes store version 7 and adds the provider's request ids to `Speech` and
  `Transcript`, which Part 1 builds on. The part of the OpenAI plan that reads OpenAI's daily bill is
  not on GitHub yet; it takes the next store version if it lands first, so Part 1 takes whichever number
  is free then. Part 7 needs the OpenAI provider of #26.
- #25 only changes documents and manifests. Part 1 can start before it, with a small conflict.
- Parts 4 and 5 can be built beside Parts 2 and 3.

## Global constraints

- Every constraint of the earlier plans holds: Apache-2.0; no `unwrap`, `expect`, `panic!`, `todo!()`,
  `unimplemented!()` or `dbg!` outside tests and the test kit; `missing_docs` denied; files under about
  400 lines; conventional commits; no attribution lines in commits or pull requests.
- A request without the new fields behaves exactly as before. The existing tests of whole answers pass
  unchanged in every part.
- No key, provider text, transcript or audio in a log line, a row or an error. Gemini's live address
  takes its key in the query, so no error or log of that adapter repeats the address.
- A capability is `done` only after its live run and its run through the gateway, as design section 7
  says.
- New dependencies pass `cargo-deny`. axum and the adapters use one version of `tokio-tungstenite`.

## To verify on the live runs

1. Whether Gemini's speech stream reports its tokens in `interaction.completed`, as the reference says.
2. Whether `gemini-transcribe-live-1` takes the messages of the guide for its older sibling, and
   whether its key may go in a header.
3. Whether Deepgram's `multi` writes Hindi and Gujarati in their own scripts.
4. Whether Gnani counts silence in the hours it bills, and Deepgram the time a connection is held open.
5. Whether `gpt-live-transcribe`'s deltas are ever taken back, how it does in Hindi and Gujarati, and
   how long an uncommitted phrase may be.
6. The exact fields of OpenAI's events in its current SDK, which the build reads before it writes them.
7. Time to first sound and first words for each provider, measured from India.
