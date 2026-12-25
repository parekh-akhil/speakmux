# 0013. Speech sent on while it is made

## Status

Accepted, 2026-12-23.

This record adds to [record 0005](0005-routing-retries-and-health.md): a call may
end at its first sound (points 1 and 3). It changes
[record 0006](0006-http-server-and-public-api.md) in one place: `stream_format`
takes `sse` too, and `audio` starts the answer early (point 2). The rest of
records 0002 to 0011 stands. Number 0012 is kept for what OpenAI bills, which is
planned in [stage 6c](../plans/2026-12-21-m6c-openai.md). The plan that builds
this record is [stage 6d](../plans/2026-12-23-m6d-streaming.md), which also
plans live transcription; that gets a record of its own.

## Context

The gateway waited for the whole answer of a provider before it sent any of it.
Deepgram, Gemini and Gnani can send speech while they make it, read on
2026-12-23, so the first sound could reach a listener much sooner. Groq cannot,
and OpenAI's speech models shut down on 2027-01-06.

A stream cannot be taken back. Once a client has heard half a sentence, another
provider can only start it again, in another voice.

## Decision

### 1. The first sound is the commit point

An adapter gives speech through `TtsProvider::stream`: audio in pieces. An
adapter that cannot stream needs no change, because the default waits for
`synthesize` and gives its audio as one piece.

The chain engine calls a target and waits for its first sound. Until then
retries, fallback, limits and deadlines work as for any request, and the step's
deadline covers the time to that sound. A JSON error, an empty answer and a file
with a header and no samples are failures here, so the chain moves on.

From the first sound on, the request belongs to that target. The one limit is
the longest wait for the next piece, `[streaming] idle_timeout_ms` (15 seconds).
A piece of a long text whose call fails before its own first sound is asked for
again, by the usual retry policy, within that same wait. Anything else breaks the
speech off.

### 2. An app asks with OpenAI's field

`stream_format: "audio"` gives the audio itself and `"sse"` gives OpenAI's events
`speech.audio.delta` and `speech.audio.done`. Without the field the answer is
whole, as before, with its length and with every fallback.

Speech that breaks off must not look complete. The audio form closes the
connection without the end of the body, which client libraries report as an
error. The event form ends with an event of type `error`, whose `error` object
has the shape of every other error; OpenAI's SDK raises it.

`usage` of the last event is `null` when the provider counts no tokens. The
gateway does not make up a number.

### 3. A break counts as a failure, and an early leaver as nothing

Health is told of a stream when it is over. An answer told at the first sound
would clear the count of failures each time, and a target that breaks every time
would never be set aside. A client that leaves early says nothing against the
target, which had answered.

For the `latency` strategy the time to a first sound is kept apart from the time
of a whole answer, so the two are never compared. A round robin counts both kinds
of request together.

### 4. One audio stream, whatever the provider sends

WAV has one header, written by the gateway, with `0xFFFFFFFF` for both lengths:
nobody knows them yet, and decoders then play to the end. The header of each
answer is read and left out. Every piece must have the same sample rate, channels
and sample size, or the speech breaks off; playing it at the wrong speed is
worse. Samples are cut to whole frames. Text over a target's limit can be
streamed in WAV and PCM, as it can be joined in those.

### 5. A provider that cannot stream says so

`X-Speakmux-Streamed` is `provider` when the provider sends audio while it makes
it, and `pieces` when it gives finished audio: one piece for a short text, one
after the other for a long one. The manifest capability `tts.stream` says which.

### 6. The row is written at the end

A streamed request has one row in the usage log, written when it is over, with
`streamed`, the time to the first sound (`first_ms`) and two outcomes of its own:
`stream_broken` and `client_closed`. `client_closed` is not counted as a failure.
A client that leaves before the first sound has the status 499 there. The cost
is that of all the characters, also when the client left, because the provider
was sent all of them. The mean time in **Usage** takes the time to the first
sound of a stream.

### 7. A slow client slows the provider

At most 1 MiB is held for a client. Then the gateway stops reading from the
provider until the client has read. A client that reads nothing at all is closed
by `write_timeout_ms`.

### The text of a clip follows the same rules

Added on 2026-12-24. `stream` of a transcription, OpenAI's field, gives
`transcript.text.delta` and `transcript.text.done`. The first words are the
commit point, a break ends the events with one of type `error`, and the row is
written at the end. A provider that answers only at the end gives its text as
one `delta`: that is no faster, but an app that asked for events can read the
answer.

## Consequences

- The first sound of a long text comes after its first piece from every
  provider, Groq included.
- An app that asks for a stream must be ready for one that breaks off.
- An app that sent `stream_format: "audio"` before got a whole answer with a
  `Content-Length`. It now gets a stream without one. `[streaming] enabled =
  false` brings the old behaviour back.
- The database of the usage log moves to version 8, and an older speakmux then
  refuses it.
- The adapters of Deepgram, Gemini and Gnani give audio as it is made. The two
  that send events are asked for raw PCM also when the client wants WAV, and
  write the header themselves, because neither provider says whether each
  event of a WAV answer has a header of its own.
