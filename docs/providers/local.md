# This computer

`local` is the provider that is no provider: speakmux itself writes speech down and speaks, with a model on
your own computer. It needs no account, no key and no network, and it costs nothing. The library that runs the models is
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx).

It serves speech to text and text to speech.

## Set it up

```bash
speakmux provider add local
speakmux model get omnilingual-1b
speakmux transcribe recording.wav --model local/omnilingual-1b

speakmux model get supertonic-3
speakmux say "Good morning" --out morning.wav --model local/supertonic-3 --voice female-1
```

`speakmux setup` asks for all of this. On the web page, choose **Services**, **Add a service** and "This
computer", then **Download** under **Models on this computer**.

In the settings file that is one line:

```toml
[providers.local]
```

An entry of this kind takes no `credentials`, `base_url`, `strategy`, `passthrough` or proxy, because nothing
leaves the computer: such a setting is refused. `stt_models` and `tts_models` choose among the models below, as
for any provider. The
settings of [`[local]`](../configuration.md#local) say where the models are, how many threads they use and how
long one stays in memory.

The `lite` downloads have no local speech, and neither has a program built from source without
`--features local-speech` ([install.md](../install.md#build-it-from-source)). In them a request is refused with `unsupported_capability`, and its
route goes on.

## Speech to text

| Model | Languages | Memory while loaded | A clip of 4 to 6 seconds took |
| --- | --- | --- | --- |
| `whisper-turbo` | About 100 languages, with punctuation. Tried: English with names, Hindi with a wrong word here and there. **Not Gujarati**: it repeats itself or writes nonsense | 1.8 GB | 1.4 to 2.8 s |
| `omnilingual-1b` | More than 1,600 languages by Meta's account. Tried: Hindi and Gujarati nearly word for word. No punctuation and no capitals; English names are misspelt | 1.4 GB | 1.2 to 1.8 s |
| `parakeet-v3` | 25 languages of Europe, with punctuation. Tried: English, with a slip here and there; a sentence each of German, French and Spanish. **No Hindi, no Gujarati**: it writes nonsense for them | 0.9 GB | 0.4 to 0.5 s |
| `whisper-base` | English only | not measured | 0.3 to 1.1 s |
| `omnilingual-300m` | As the larger one, with more slips. Tried: Hindi; weaker Gujarati | 0.8 GB | 0.4 to 1.0 s |

Measured on 2026-12-24 on Linux with 4 cores of a 2.1 GHz Xeon, on ten short clips of one voice; Parakeet on
2026-12-31 on a computer of the same kind. That rules a model out and does not rank two close ones. [commands.md](../commands.md#speakmux-model-models-on-this-computer)
has the sizes and licences.

`parakeet-v3` is NVIDIA's Parakeet TDT 0.6B v3, for Bulgarian, Croatian, Czech, Danish, Dutch, English, Estonian,
Finnish, French, German, Greek, Hungarian, Italian, Latvian, Lithuanian, Maltese, Polish, Portuguese, Romanian,
Russian, Slovak, Slovenian, Spanish, Swedish and Ukrainian. It is the quick one for them. It knows no language of
India: a request that names one is refused, and one that names none gets nonsense, so send `language` where Hindi
or Gujarati may come.

A request that names Gujarati is refused by Whisper and Parakeet with `unsupported_language`, so a route can try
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

### What a request may ask

- **Recordings**: WAV, MP3, FLAC and Ogg Vorbis, at any sample rate, up to two hours. Opus, M4A and WebM are
  refused with `unsupported_format`.
- **`language`**: Whisper writes the language it is told. Without one it finds the language of each piece of
  the recording. Omnilingual and Parakeet always find it themselves, and a `language` they know changes nothing.
- **`prompt`, `verbose_json` and timings** are refused with `unsupported_capability`, and a route goes on.
- **Live transcription** is refused: the models read finished recordings.

A long recording is cut into pieces of 15 to 30 seconds (20 to 40 for Omnilingual, 10 to 20 for Parakeet), each at the quietest moment
in it, and a piece without any sound is left out.

## Text to speech

| Model | Languages | Voices | Memory while loaded | A sentence of 4 seconds took |
| --- | --- | --- | --- | --- |
| `supertonic-3` | 31 languages. Tried: English and Hindi | Ten, each for every language | 0.3 GB | 1 s |
| `paradee-1.3` | English, Hindi, French and Spanish, all tried. English is good, Hindi has some sounds blurred | Eight, each for one language | 0.25 GB | 0.1 to 0.2 s |

Take Supertonic for the clearest Hindi and for the other languages, and Paradee for a small or slow computer and for
quick answers.

### Supertonic

`supertonic-3` speaks **31 languages** by its makers' account, in ten voices: `female-1` to `female-5` and
`male-1` to `male-5`. They are Arabic, Bulgarian, Croatian, Czech, Danish, Dutch, English, Estonian, Finnish, French,
German, Greek, Hindi, Hungarian, Indonesian, Italian, Japanese, Korean, Latvian, Lithuanian, Polish, Portuguese,
Romanian, Russian, Slovak, Slovenian, Spanish, Swedish, Turkish, Ukrainian and Vietnamese. English and Hindi were
tried, also mixed in one sentence. If you speak one of the others, tell us in an issue how it sounds. Text in any other
language is refused with `unsupported_language`, and a route goes on.

- **`language`** is not needed. With one the model is told it, without one it reads the text as it finds it.
- **`speed`** may be 0.7 to 2.0. Over 1.0 speakmux shortens the sound and keeps its pitch, because the model
  itself left out words when it hurried. Another speed is refused with `unsupported_capability`, and a route
  goes on.
- **Formats** are `wav`, at 44100 samples a second, and `pcm`, at the 24000 a second of the gateway. MP3, Opus
  and the others are refused with `unsupported_format`.
- **`instructions`** are ignored, and `X-Speakmux-Ignored` says so.
- **Signs alone**, such as `...` or an emoji, are refused: the model makes a sound for them that is no word.
- **A long text** is spoken a few sentences at a time, and an answer that is
  [streamed](../api.md#streamed-speech) gives each of them as soon as it is made.

It took 0.6 s for two words, 1 s for a sentence of 4 seconds, and 12 s for a text of 56 seconds, whose first
sound came after 2 s when it was streamed. The first request loads the model first, which takes 1 to 5 seconds. It
takes 0.3 GB of memory. All this was measured on the computer named above, on two threads.

Two things to know: rupee amounts and dates in digits come out odd in English, so write them out in words; and
`female-4` swallowed the last word of a short Hindi sentence once in ten tries. The other voices did not.

### Paradee

`paradee-1.3` is [Paradee-8M v1.3](https://huggingface.co/sahilmahendrakar/Paradee-8M-v1.3), a model of about 8 million
weights that was taught by Kokoro. The voice chooses the language:

| Voice | Speaks | Sounds like |
| --- | --- | --- |
| `af_heart` | English, American | a woman |
| `am_puck` | English, American | a man |
| `bf_isabella` | English, British | a woman |
| `bm_fable` | English, British | a man |
| `hf_alpha` | Hindi | a woman |
| `hm_omega` | Hindi | a man |
| `ff_siwis` | French | a woman |
| `em_alex` | Spanish | a man |

```bash
speakmux model get paradee-1.3
speakmux say "आज मौसम कैसा है?" --out hindi.wav --model local/paradee-1.3 --voice hf_alpha
```

- **How good it is.** Each of two voices spoke ten sentences, and Whisper turbo wrote them down. It got every word of
  the English right. Of the Hindi it wrote 13 to 15 words in 100 differently, and 8 in 100 of Supertonic's; many of these are
  other spellings. ड़, ट and ण are the weak sounds of the Hindi voices: "सड़क" came out as "सरक". Omnilingual, which
  wrote down the same clips, found one Hindi voice of Paradee better than Supertonic's and the other about the same.
- **English words in a Hindi sentence** are spoken with Hindi sounds, also when they are in Latin letters. Hindi
  letters are nothing an English, French or Spanish voice can read.
- **`language`** is not needed. A language that is not that of the voice, or a text mostly in letters the voice
  cannot read, is refused with `unsupported_language`, and a route goes on.
- **`speed`**, **`instructions`**, **signs alone** and **long texts** are treated as for Supertonic. **Formats** are
  the same, with `wav` at 24000 samples a second.
- **Numbers and amounts** are read in words: "$4.50" was heard right.

A text of 51 seconds took 1.8 s, on two threads. No Gujarati voice exists.

## Time and memory

- The first request loads the model, which takes 3 to 4 seconds for a large one for speech to text, and it stays loaded for ten
  minutes after the last request. `keep_loaded_minutes` changes that.
- **One request at a time for each model.** Each uses all the threads it may, so two at once would finish no
  sooner. The others wait, and the wait counts towards the deadline of their route.
- **A long recording needs a long deadline.** An hour of speech takes minutes. A request that names
  `local/...` directly has `direct_deadline_ms` of `[server]`, 30 seconds by default; a route has its own
  `deadline_ms`. When the deadline passes, a model for speech to text is stopped, and the next request loads it
  again. One that speaks ends the few sentences it is at and stays loaded, also when a listener goes away.

## When something fails

A model runs in a process of its own, which the gateway starts and ends: the library ends its process over some
damaged files, and the gateway must not end with it. When that happens the one request gets 502
`provider_error`, and the next one starts the process again.

A model that is not on this computer, or whose files were changed, gets the same code with a message that names
`speakmux model get`. It does not count as a failure of the provider, so it is used as soon as it is there.

## Privacy

The recording or the text goes from the gateway to its own process on the same computer, and nowhere else.
speakmux writes neither to its log. The download of a model, which you start yourself, is the only
connection it makes: to GitHub, and for Paradee also to Hugging Face.

## Status

The tests use a stand-in for the process that runs a model. On 2026-12-25, on Linux, `speakmux model get`
downloaded the five models there were. A running gateway wrote down clips of `testdata/audio` with four of them, and
spoke English and Hindi with Supertonic, which Whisper turbo read back word for word. `parakeet-v3` was
downloaded and tried the same way on 2026-12-31, also with a recording of 76 seconds, and so was
`paradee-1.3`. The live tests repeat that
for Whisper turbo, Omnilingual 1B, Parakeet, Supertonic and Paradee:

```bash
SPEAKMUX_PROGRAM="$PWD/target/release/speakmux" SPEAKMUX_LOCAL_MODELS=~/.speakmux/models \
cargo test -p speakmux-providers --lib local::live -- --ignored --test-threads=1
```

`whisper-base` and `supertonic-3` have spoken and transcribed on Linux, macOS and Windows, in the workflow `Local models`,
which runs every week. The larger ones have run on Linux only. [PROVIDERS.md](../../PROVIDERS.md) has the status
of each capability.

## Licences

Whisper is under the MIT licence, Omnilingual and Paradee under Apache 2.0: all may be used for anything, also to earn
money. So may Parakeet, which is under CC BY 4.0: whoever passes the model on must name NVIDIA as its maker, and the
`README.md` in its folder does. Supertonic is under OpenRAIL-M: it may be used, also to earn money, but not for a list of purposes, such
as medical advice or passing as a real person, and **whoever hears its speech must be told that a machine made
it**. `speakmux model get` shows the licence before it downloads. sherpa-onnx is under Apache 2.0.

The English dictionaries for Paradee are those of [misaki](https://github.com/hexgrad/misaki), under Apache 2.0, in
the Rust crate `misaki-rs`, under the MIT licence.
