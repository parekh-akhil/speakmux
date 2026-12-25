# speakmux Milestone 7 (Local Engines and Model Downloads) Implementation Plan

Status: accepted, 2026-12-25. The owner took every suggested answer.

**Goal:** speech to text and text to speech on the owner's own computer, with no provider account, no key
and no network once the models are downloaded. A local model is one more target: a route can start with it
and fall back to a cloud provider, or the other way round.

```text
speakmux model list                  # what there is, its size, its licence, what is downloaded
speakmux model get omnilingual-1b    # shows the licence, asks, downloads, checks
speakmux provider add local          # no key is asked for
speakmux transcribe clip.wav --model local/omnilingual-1b
```

**Architecture:** a new crate, `speakmux-local`, holds the engine (sherpa-onnx, linked into the program),
the list of models and the downloader. It implements the same `SttProvider` and `TtsProvider` traits as the
cloud adapters, so routes, fallback, limits, the usage log and the playground work on it unchanged.

**Tech stack:** `sherpa-onnx` 2.0.4 exactly, `symphonia` for MP3, FLAC and Ogg Vorbis, `tar` and `bzip2`
for the archives; `reqwest` and `sha2` are in use. No `unsafe` of our own.

**Spec:** `docs/design.md` sections 5.4, 5.6, 5.7 and 6; decision record 0016, which Part 1 writes.

**Depends on:** main at `a66e1c3`. No store migration is needed.

## What was measured

On 2026-12-24, on Linux with 4 cores of a 2.1 GHz Xeon, with the maintainer's own clips in
`testdata/audio`, sherpa-onnx 2.0.4 and the int8 models of its own release pages. These are ten short clips
of one voice: enough to rule a model out, not to rank two close ones. A desktop processor should be faster
(expected, not measured).

### Speech to text

| Model | Download | On disk | Memory | A 4 to 6 second clip takes | English | Hindi | Gujarati |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Whisper tiny | 111 MB | 103 MB | | 0.3 to 1.0 s | poor | unusable | unusable |
| Whisper base | 198 MB | 160 MB | | 0.3 to 1.1 s | good, some slips | unusable | unusable |
| Whisper small | 610 MB | 375 MB | | 1.4 to 5 s | right | poor | unusable |
| Whisper medium | 1,842 MB | 946 MB | | 6 to 27 s | not tried | good | wrong script |
| **Whisper large-v3-turbo** | 538 MB | 1,037 MB | 1.5 to 1.8 GB | 1.4 to 2.8 s | **right, names too** | good, a wrong word here and there | fails: repeats itself or writes nonsense |
| Omnilingual 300M (Meta) | 279 MB | 366 MB | 0.8 GB | 0.4 to 1.0 s | understandable, misspelt | good, once in another script | two clips of three |
| **Omnilingual 1B (Meta)** | 751 MB | 1,032 MB | 1.4 GB | 1.2 to 1.8 s | understandable, names misspelt | **nearly exact** | **nearly exact** |
| Qwen3-ASR 0.6B | 838 MB | 987 MB | 1.6 GB | 1.3 to 2.6 s | right | good; one clip of three wrong | not supported |

What this changes in the design:

- **The design names Whisper alone. Whisper cannot do Gujarati.** The turbo model turned
  "આજે સુરતમાં હવામાન કેવું છે?" into a repeated syllable. Omnilingual 1B gave "આજે સૂરતમાં હવામાન કેવું છે".
- Omnilingual writes no capitals and no punctuation, and takes no language hint: it finds the language itself.
- The library stops a Whisper transcript at 6 tokens a second unless told otherwise. Hindi needs more, so
  with the default the ends of Hindi sentences are cut off with only a warning in the log. The adapter sets
  the limit itself, and bounds it so that a model that repeats itself is stopped.
- Whisper reads the first 30 seconds of a clip and drops the rest; Omnilingual given 56 seconds at once
  returned nonsense. Long clips have to be split at pauses.

### Text to speech

| Model | Download | On disk | Memory | Speed | English | Hindi | Gujarati |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **Supertonic 3** | 123 MB | 145 MB | 0.3 GB | about 3 times faster than it plays | yes | yes | no |
| Kokoro v1.0 | 127 MB | 160 MB | 0.4 GB | about as fast as it plays | drops words it does not know | no dictionary for it | no |
| Piper, Hindi voices | 65 MB | 63 MB | | | no | makes no sound in 2.x | no |

- Speech from Supertonic was read back by Whisper turbo: the English word for word, the Hindi with one
  spelling changed. Nobody has judged yet how it sounds.
- **The design names Kokoro for English. It leaves out what is not in its dictionary, and says so only in the
  log.** "The report is ready for Priya Deshmukh" was spoken without the name. Version 2.0 of the library
  removed espeak-ng, which is GPL, and with it the guess at unknown words.
- Piper's Hindi voices need espeak-ng for the same reason, and the one tried (`pratham`) may not be used
  commercially.

### The library

- 2.0.4, of 2026-12-09, is the newest version. Apache-2.0. Its Rust crate is made by the same project.
- A small Rust program with it was built and run on Linux x86_64. It adds about 32 MB to the program and
  needs glibc 2.34 and the C++ library of GCC 12: Ubuntu 22.04, Debian 12 or later.
- The project publishes ready static libraries for all five targets of our CI. Their checksums were
  compared with the published list. **Only Linux x86_64 has been linked.** Intel Mac, Apple silicon, Linux
  aarch64 and Windows are proven by the CI run of Part 1, which is why that part comes first.
- The Windows library is built for the static C runtime, so our Windows program has to be too
  (`+crt-static`). It then needs no Visual C++ package on the user's computer.
- The crate's build script downloads the library and **does not check it**. We give it a copy that we
  checked.
- A damaged or missing model file gives an error in some cases. In others the library ends the program;
  see "Outcome".

## Decisions

### 1. Which models to offer **(owner)**

- **Suggested: five.** `whisper-turbo` (English and about 100 languages), `omnilingual-1b` (Hindi,
  Gujarati, other Indian languages), their small versions `whisper-base` and `omnilingual-300m` for slow
  computers, and `supertonic-3` for speech in English and Hindi. No Kokoro.
- Or: Whisper and Kokoro as the design says. Then no local Gujarati, and names go missing from English
  speech.

### 2. Speech in Gujarati **(owner)**

- **Suggested: not offered locally, as the design says.** A Gujarati request is refused before anything runs,
  and a route goes on to its next target, such as Gnani.
- Or: Meta's MMS voice as a download marked "not for commercial use". It has not been tried.

### 3. When a model is downloaded **(owner)**

- **Suggested: only when asked,** with a command or a button, which shows the size and the licence first. A
  request for a model that is not there is refused with a message that names the command, and a route goes on.
- Or: at the first request, as the design says. An app would wait minutes for 500 to 750 MB and give up, and
  nobody would have seen the licence.

### 4. A yes to each licence **(owner)**

- **Suggested: show it and ask, for every model.** Whisper is MIT, Omnilingual Apache-2.0. Supertonic's is
  OpenRAIL-M: free to use, but not for a list of purposes (medical advice, impersonation and others), and
  speech that is passed on must be said to be made by a machine. The page about local models says so too.
- Or: show the licence's name only.

### 5. The ready-made library **(owner)**

- **Suggested: use the project's own ready-made library,** one exact version, with its checksum written in our
  repository and checked before every build. `CONTRIBUTING.md` says that dependencies come from crates.io;
  this becomes the one named exception. `deny.toml` gains two permissive licences: `CDLA-Permissive-2.0`
  (a list of certificates, used only while building) and `bzip2-1.0.6`.
- Or: build the library from its source in our CI. Nothing ready-made is trusted, but each of the five
  builds takes much longer and needs a C++ toolchain.

### 6. Smaller choices, decided here

- **In a release, local speech is built in; from source it is a switch.** `cargo build` alone needs no
  download. `cargo xtask local-engine` fetches and checks the library, and then
  `cargo build --release --features local-speech` uses it. CI builds with it on all five machines. A program
  without it knows the provider `local` and says that this build has no local speech.
- **Where models live:** `models/` in the speakmux home folder; `[local] models_dir` moves it.
- **Where they come from:** the archives on the library's GitHub release pages, each with its size and
  SHA-256 written in our list. Only the files that are used are kept, because the Whisper archives hold
  everything twice.
- **One settings entry,** `[providers.local]` with `kind = "local"` and no `credentials`. The rule that every
  provider needs a key becomes a property of its kind.
- **One request at a time for each model.** Each uses every core it is allowed, so two at once finish no
  sooner. Others wait their turn within the route's deadline. `[local] threads` sets the cores; the default is
  half of them, and four at most.
- **Memory:** a model is loaded at its first request (about 3 to 4 seconds here) and let go after ten minutes without
  one. `[local] keep_loaded_minutes` changes that.
- **What a clip may be:** WAV, MP3, FLAC or Ogg Vorbis, any sample rate. Opus and M4A are refused with
  `unsupported_format`, and a route goes on.
- **Long clips** are split at pauses with Silero's voice detector (0.6 MB, MIT, fetched with the first
  model), each piece is read alone, and the texts are joined.
- **Speech comes as WAV or PCM.** Streaming sends each sentence when it is made.
- **Cost is shown as zero,** and the models carry the badge "On your computer".
- **Not in this plan:** live transcription on local models, graphics cards, a model file of one's own,
  Kokoro, voice cloning, word timings.

## Settings

```toml
[providers.local]
kind = "local"

[local]                      # all optional
models_dir = "D:/speakmux-models"
threads = 4
keep_loaded_minutes = 10
```

A route that stays local where it can, and sends Gujarati speech elsewhere:

```toml
[chains.default-tts]
kind = "tts"
deadline_ms = 30000

[[chains.default-tts.steps]]
targets = ["local/supertonic-3"]

[[chains.default-tts.steps]]
targets = ["gnani/timbre-v3.0"]
```

## How a download works

1. The command or the page shows the name, size, licence and free disk space, and asks.
2. The archive is written to `models/.partial/`. A broken download goes on where it stopped.
3. Its SHA-256 is computed as it arrives. A wrong one deletes it and says so.
4. The needed files are unpacked beside it by name: no path from the archive is followed, and links are
   refused.
5. The folder is renamed into place, so a model is either whole or not there.

It runs in the gateway when one runs, so closing the page does not stop it, and in the command otherwise. One
function makes the HTTP client, so that milestone 8's outbound proxy can be given to it.

## Parts

Each part is one pull request that leaves main working, with its docs, changelog and tests. Pushing, opening
and merging wait for the owner, as in the other stages.

| Part | Branch | What it adds |
| --- | --- | --- |
| 1 | `local-engine-build` | The crate, the checked library, the feature, the static Windows runtime, CI on five machines, decision record 0016 |
| 2 | `local-model-downloads` | The list of models, the downloader, `speakmux model list`, `get` and `remove`, the admin calls |
| 3 | `local-speech-to-text` | A provider with no key, decoding and resampling, splitting at pauses, Whisper and Omnilingual |
| 4 | `local-text-to-speech` | Supertonic, its ten voices, streaming by sentence |
| 5 | `local-models-page` | The page: adding "This computer" with no key, downloads with progress, removing; `speakmux setup` offers it |

**Order with other work:** streaming changes the adapters and the Listen page, and milestone 8 changes how
the HTTP client is made. Parts 1, 2 and 4 share little with either. Part 3 changes the credential rule in the
settings, and Part 5 the Services page; whoever merges second settles those.

## Tests

- **In CI, no model is downloaded.** The adapter's rules (queue, unloading, splitting, joining, limits,
  errors) are tested against a stand-in for the engine; the downloader against a local server that breaks off,
  sends a wrong file, or sends an archive with a hostile path; the real library is linked and called with a
  damaged model on all five machines.
- **Live tests** are `#[ignore]`d as for every provider, and need no key: they run the maintainer's clips
  through the real models. A weekly CI job runs them with the smallest two models on all five machines, so
  Intel Mac and Windows are heard from too.
- **On the owner's Windows PC, after Part 4:** download, speak, transcribe, with the network off. About
  fifteen minutes. It gives the real speed on an ordinary computer and an ear for Supertonic's Hindi.

## To verify while building

- That all five targets link, and that the Windows program with the static runtime still starts in the
  background.
- The licences of Silero's detector and of the converted Whisper files, at their source.
- That the library shares a program with SQLite and `ring` without clashing names.
- Whether Whisper's sentence timings are good enough for `verbose_json`; if not, it is refused.
- What the per-language Gujarati and Hindi packs of AI4Bharat's IndicConformer give (137 MB, MIT). They are
  on Hugging Face only, which could not be reached from the workspace. They could replace `omnilingual-300m`.

## Outcome: what differs from the plan

Part 1:

- **The library can end the program it is in.** A damaged list of tokens or settings file does it, and so
  did a clip of a tenth of a second given in two pieces. A gateway must not stop because of one request,
  so from Part 3 on it runs the models in a process of its own, a hidden command of the same program. When
  that process ends, the one request fails, the route goes on, and the next request starts it again.
  Letting a model go after ten minutes is then the end of that process, which gives back all its memory.
- `cargo xtask local-engine` compares the checksum each time it runs, not each time the project is built.
- A third permissive licence, `MIT-0`, is needed, and each of the three is allowed for one package only.
- `speakmux --version` has a second line that says which speech library the build has.
- A transcript that reaches the token limit is an error, so that a route moves on when a model repeats
  itself, as Whisper does with Gujarati.

Part 2:

- **A download names the licence that was agreed to.** The admin API refuses one without it, so no page or
  script can fetch a model without having seen its licence.
- Downloads are made one after the other. A second one waits. They go through the proxy of `[network]`, and
  follow the redirect that GitHub sends, which the clients for providers do not.
- Removing a model that is being downloaded stops the download; there is no command of its own for that.
- `[local]` has only `models_dir` so far. `threads` and `keep_loaded_minutes` come with Part 3, which uses them.
- The archives stay `.tar.bz2`, so unpacking takes longer than the download on a fast line: a
  minute for the largest, on the computer of the measurements above.
- While a command downloads because no gateway runs, none can be started with the same settings.

Part 3:

- **A long recording is cut at its quietest moment, without Silero's detector.** Between 15 and 30 seconds
  (20 and 40 for Omnilingual) the quietest fifth of a second is the cut, and a piece without any sound is
  left out. A recording of 56 seconds in three languages was cut between sentences. That saves a second model
  and its download.
- Reading the recording happens in the process that runs the model too, so a damaged file can harm no more
  than its own request.
- A request that its route no longer waits for ends the process of its model, because the library cannot be
  stopped in the middle. The next request opens the model again.
- `threads = 0` means half of the cores and four at most, so that the documented default is the same on every
  computer.
- **A model that is not there is refused with what to do,** and does not count as a failure of the target, so
  a route uses it as soon as it was downloaded.
- Whisper turbo's list of languages leaves out Gujarati, and Whisper base lists English only, so a request
  that names another language goes on to the next target. Omnilingual lists none.
- A request with a `prompt` or for timings is refused, as other adapters do with what they cannot do.
- The Services page adds "This computer" with no key already in this part. The downloads come with Part 5.

Part 4:

- **speakmux makes speech faster itself.** The makers name speeds of 0.7 to 2.0, but when Whisper and Omnilingual
  read short sentences back, the model had left out words, in Hindi from 1.1 on. So it speaks at its usual speed
  and the sound is shortened without a change of pitch, by overlapping windows of it. At 1.5 every sentence that
  was tried came back whole, and at 2.0 the English ones did.
- **The silence at the ends is cut.** The model makes about half a second of it before and after each piece, which
  would delay the first word and part sentences by more than a second. A tenth of a second stays before, three
  tenths after.
- A text is spoken in pieces of at most 300 characters, as its makers do, and not sentence by sentence: a short
  piece takes nearly as long as one twice its length. The first has at most 120, so that it comes soon.
- **A piece is spoken to its end when nobody waits for it any more.** That takes a second or two, less than
  loading the model for the next listener.
- The voices are named `female-1` to `male-5`, because the file of the model numbers them and holds no names.
- All 31 languages of the makers are listed. Only English and Hindi were tried.

Part 5:

- The models have a panel of their own on the Services page, below the services, and not a page. It is shown once
  the service for this computer is added.
- `speakmux setup` offers a model for each side that has none here, and puts only models that are here into the
  routes it makes. With `--yes` it downloads nothing, because the licence needs its owner's own yes.
- The weekly run with the two smallest models passed on all five machines on December 25. From an empty cache, an
  Intel Mac took 4 seconds to speak a short sentence and 5 to write it down, and Windows 2 and 1.

## Pages

| What | Where |
| --- | --- |
| sherpa-onnx, its crate and libraries | https://github.com/k2-fsa/sherpa-onnx/releases/tag/v2.0.4, https://crates.io/crates/sherpa-onnx |
| Models and their checksums | https://github.com/k2-fsa/sherpa-onnx/releases/tag/asr-models, https://github.com/k2-fsa/sherpa-onnx/releases/tag/tts-models |
| Supertonic 3 and its licence | https://huggingface.co/Supertone/supertonic-3 (copies of 2026-12-23 and 24) |
| IndicConformer | https://huggingface.co/ai4bharat/indic-conformer-600m-multilingual (copy of 2026-12-19) |
