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
