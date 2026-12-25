# 0014. Live transcription over a WebSocket

## Status

Accepted, 2026-12-24.

This record adds to [record 0005](0005-routing-retries-and-health.md): a call may
end when a session is open (point 2). It adds an endpoint and three error codes to
[record 0006](0006-http-server-and-public-api.md). It follows
[record 0013](0013-streamed-speech.md), whose rules for a break, for health and for
the usage row hold here too. The plan that builds it is
[stage 6d](../plans/2026-12-23-m6d-streaming.md).

## Context

A transcription took a finished clip. Deepgram, Gemini, Gnani and OpenAI can
transcribe speech while it is spoken, read on 2026-12-23, each over a WebSocket
with messages of its own. An app should need one form for all of them.

Audio goes in and words come out at the same time, for minutes. Neither the
request and answer of the other endpoints nor events in one direction fit that.

## Decision

### 1. The form is OpenAI's Realtime transcription session

`GET /v1/realtime?intent=transcription` takes `session.update`,
`input_audio_buffer.append` and `input_audio_buffer.commit`, and gives OpenAI's
events. What OpenAI has no place for goes in a field `speakmux`: the provider
that answers, and the words with their times.

OpenAI's `delta` holds words that stay. Providers also give words that may still
change, seconds earlier, and a client that knows only OpenAI's events must not
take them for settled. They come as an event of our own,
`speakmux.transcript.partial`, which such a client skips.

A field of the settings that the gateway does not know is skipped. A setting it
knows and cannot follow is an error that names it. Settings cannot change once a
session is open, because no provider can change all of them.

### 2. The open session is the commit point

An adapter opens a session with `SttProvider::live`; the default refuses with
`unsupported_capability`, so a chain passes over it. Until a provider has opened
one, retries, fallback, limits and the deadline of the step work as for any
request, and at most 5 seconds of audio are held. After that the session belongs
to its target. Another provider could only start again without the audio that is
gone.

### 3. The gateway brings the audio to the provider's rate

A client may send mono 16-bit PCM at 8, 16, 24 or 48 kHz. A provider that
takes other rates gets the audio converted, so that a chain can hold providers
with different needs.

### 4. A phrase is ended by a silence or by the client

The default is a silence of 500 milliseconds, as OpenAI's. With
`turn_detection: null` only `commit` ends a phrase, and every `commit` gets one
`completed`, also when nothing was said, so that a client can wait for it.

### 5. Without a language, a session asks for many

Deepgram finds the language of a clip, not that of live audio. A session that
names none gets `language=multi`, its model for ten languages, at the higher
price of that model. The estimate uses that price.

### 6. Sessions have limits of their own

`max_sessions` (20) counts them apart from `max_connections`, because a
connection leaves that count when it becomes a WebSocket. `max_session_seconds`
(600, and 3600 since point 11) and `client_idle_seconds` (60) end one that was forgotten, since a provider
bills by the time. At a limit the last words are still sent. When the server
stops, each session is asked to finish within `shutdown_grace_ms`.

A browser lets any page open a WebSocket to any address, without asking. A
request whose `Origin` is another site is therefore refused, with
authentication on or off.

### 7. One row for a session

It is written when the session is over, with `live`, the seconds of audio that
were sent, and the time from the first audio to the first words. A client that
closes the socket ended the session well. One that vanishes is `client_closed`.

### 8. A provider that falls silent has failed

A session that stays open while nothing comes back looks the same as one in
which nobody speaks. The gateway therefore measures the audio it sends. When a
provider has got three seconds of sound as loud as speech since it last said
anything, and says nothing for `idle_timeout_ms`, the session counts as broken.
Only a provider whose adapter can tell when it last heard from it is watched.

### 9. Phrases of providers that do not say what they answer

Gnani and Gemini give utterances, and do not say which one answers a commit.
The phrase is then complete with the last utterance that was still open, or
after 1.5 seconds without a word. When only the app ends phrases, the
utterances in between are its settled words, not phrases of their own.

### 10. A provider that finds no pauses

OpenAI's `gpt-live-transcribe` leaves the end of a phrase to the client. A
session that names `server_vad` relies on pauses, so that provider refuses it
and a chain moves on. One that leaves `turn_detection` out is taken, as OpenAI
does with this model, and `session.updated` says `null`, so that the client
knows it must commit.

Its early words are given as ones that may change, although OpenAI sends them as
`delta`: its guide calls only the text at the end of a phrase final, and says
nothing of whether the two can differ.

### 11. One session over several

A provider ends a session at a limit of its own, and any session can break. The
gateway therefore keeps the audio since the last complete phrase, at most 30
seconds of it, and goes on in another session, which hears that audio first. An
app sees one session: the ids of the phrases and the times go on.

- Who ends phrases was said to the app when the first session opened, so each
  one after it is asked for the same.
- The next session is found by the chain, as the first was. A target that broke
  is asked again before the others, and passed over after its second break in a
  row or when it had stopped answering.
- Words that were given as settled stay. The next session may hear the phrase a
  little differently, so its words come as ones that may change, and
  `completed` has the text that counts.
- A phrase is let go at the end of its last word when the provider gives times,
  and otherwise at the silence that ended it.
- Audio that is sent twice is paid for twice. The row of the usage log counts
  it, and a session that moved to another target has a row for each, because
  each has its own price.

## Consequences

- An app of OpenAI's Realtime transcription changes its address and key. One that
  relies on `input_audio_buffer.clear`, noise reduction or log probabilities does
  not work the same.
- A web page cannot send `Authorization` with a WebSocket, so an app in a browser
  needs a server of its own in between.
- The database of the usage log moves to version 9, and an older speakmux then
  refuses it.
- A new dependency, `tokio-tungstenite`, speaks the WebSocket protocol to
  providers. The connection itself is opened by the HTTP client the adapters
  already share, so the same TLS rules hold for it.
- Until a live run has been recorded, `stt.live` stays `planned`.
