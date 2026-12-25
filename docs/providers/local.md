# This computer

`local` is the provider that is no provider: speakmux itself writes speech down, with a model on your own
computer. It needs no account, no key and no network, and it costs nothing. The library that runs the models is
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx).

It serves speech to text. Speech from a model on this computer is not built yet.

## Set it up

```bash
speakmux provider add local
speakmux model get omnilingual-1b
speakmux transcribe recording.wav --model local/omnilingual-1b
```

In the settings file that is one line:

```toml
[providers.local]
```

An entry of this kind takes no `credentials`, `base_url`, `strategy`, `passthrough` or proxy, because nothing leaves the
computer: such a setting is refused. `stt_models` chooses among the models below, as for any provider. The
settings of [`[local]`](../configuration.md#local) say where the models are, how many threads they use and how
long one stays in memory.

A program built from source has local speech only with `--features local-speech`; see
[CONTRIBUTING](../../CONTRIBUTING.md). Without it a request is refused with `unsupported_capability`, and its
route goes on.

## Models

| Model | Languages | Memory while loaded | A clip of 4 to 6 seconds took |
| --- | --- | --- | --- |
| `whisper-turbo` | English with names and punctuation, Hindi with a wrong word here and there. About 100 languages in all, the others not tried. **No Gujarati**: it repeats itself or writes nonsense | 1.8 GB | 1.4 to 2.8 s |
| `omnilingual-1b` | Hindi and Gujarati nearly word for word, and more than 1,600 languages by Meta's account. No punctuation and no capitals; English names are misspelt | 1.4 GB | 1.2 to 1.8 s |
| `whisper-base` | English only | not measured | 0.3 to 1.1 s |
| `omnilingual-300m` | Hindi; weaker Gujarati | 0.8 GB | 0.4 to 1.0 s |

Measured on 2026-12-24 on Linux with 4 cores of a 2.1 GHz Xeon, on ten short clips of one voice. That rules a
model out and does not rank two close ones. [commands.md](../commands.md#speakmux-model-models-on-this-computer)
has the sizes and licences.

A request that names Gujarati is refused by the Whisper models with `unsupported_language`, so a route can try
Whisper first and Omnilingual after it:

```toml
[chains.default-stt]
kind = "stt"
deadline_ms = 60000

[[chains.default-stt.steps]]
targets = ["local/whisper-turbo"]

[[chains.default-stt.steps]]
targets = ["local/omnilingual-1b"]
```

An app that does not name the language gets what Whisper makes of it. For Gujarati without a name for it, ask
Omnilingual.

## What a request may ask

- **Recordings**: WAV, MP3, FLAC and Ogg Vorbis, at any sample rate, up to two hours. Opus, M4A and WebM are
  refused with `unsupported_format`.
- **`language`**: Whisper writes the language it is told. Without one it finds the language of each piece of
  the recording. Omnilingual always finds it itself, and a `language` changes nothing.
- **`prompt`, `verbose_json` and timings** are refused with `unsupported_capability`, and a route goes on.
- **Live transcription** is refused: the models read finished recordings.

A long recording is cut into pieces of 15 to 30 seconds (20 to 40 for Omnilingual), each at the quietest moment
in it, and a piece without any sound is left out.

## Time and memory

- The first request loads the model, which takes 3 to 4 seconds for a large one, and it stays loaded for ten
  minutes after the last request. `keep_loaded_minutes` changes that.
- **One request at a time for each model.** Each uses all the threads it may, so two at once would finish no
  sooner. The others wait, and the wait counts towards the deadline of their route.
- **A long recording needs a long deadline.** An hour of speech takes minutes. A request that names
  `local/...` directly has `direct_deadline_ms` of `[server]`, 30 seconds by default; a route has its own
  `deadline_ms`. When the deadline passes, the model is stopped, and the next request loads it again.

## When something fails

A model runs in a process of its own, which the gateway starts and ends: the library ends its process over some
damaged files, and the gateway must not end with it. When that happens the one request gets 502
`provider_error`, and the next one starts the process again.

A model that is not on this computer, or whose files were changed, gets the same code with a message that names
`speakmux model get`. It does not count as a failure of the provider, so it is used as soon as it is there.

## Privacy

The recording goes from the gateway to its own process on the same computer, and nowhere else. speakmux writes
neither the recording nor the words to its log. The download of a model, which you start yourself, is the only
connection it makes, to GitHub.

## Status

The tests use a stand-in for the process that runs a model. On 2026-12-25, on Linux, `speakmux model get`
downloaded each of the four models and a running gateway wrote down clips of `testdata/audio` with it. The live
tests repeat that for Whisper turbo and Omnilingual 1B:

```bash
SPEAKMUX_PROGRAM="$PWD/target/release/speakmux" SPEAKMUX_LOCAL_MODELS=~/.speakmux/models \
cargo test -p speakmux-providers --lib local::live -- --ignored --test-threads=1
```

Windows and macOS build and start the library in CI; no model has been run there yet. [PROVIDERS.md](../../PROVIDERS.md) has the status
of each capability.

## Licences

Whisper is under the MIT licence and Omnilingual under Apache 2.0: both may be used for anything, also to earn
money. `speakmux model get` shows the licence before it downloads. sherpa-onnx is under Apache 2.0.
