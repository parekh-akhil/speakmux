# End-to-end runs

`local-models.sh` runs the models of this computer: it downloads the two smallest, has one speak a
sentence and the other write it down, and needs no key. The workflow `Local models` runs it every week
on Linux, macOS and Windows.

The rest of this page is about the runs against providers.

## The run with the OpenAI Python SDK

`openai_sdk.py` calls a running speakmux gateway with the official OpenAI
Python SDK, as any OpenAI user would: only the base URL and the key differ.
The gateway passes the calls on to one provider, so a run needs that
provider's key and uses some of its quota or credit. It is started by hand and
never in CI.

There is one run for each of six providers. Each has its gateway
configuration in this folder and its checks:

| `--provider` | Configuration | Checks | Key |
| --- | --- | --- | --- |
| `groq` (the default) | `gateway.toml` | in `openai_sdk.py` | `GROQ_API_KEY` |
| `deepgram` | `deepgram.toml` | `checks_deepgram.py` | `DEEPGRAM_API_KEY` |
| `gemini` | `gemini.toml` | `checks_gemini.py` | `GEMINI_API_KEY` |
| `gnani` | `gnani.toml` | `checks_gnani.py` | `GNANI_API_KEY` |
| `openai` | `openai.toml` | `checks_openai.py` | `OPENAI_API_KEY` |
| `sarvam` | `sarvam.toml` | `checks_sarvam.py` | `SARVAM_API_KEY` |

The script prints one line per check, `PASS` or `FAIL`, and no key. It exits
with 0 when every check passed and with 1 otherwise. It stops at the first
rate-limit answer: wait before you start it again. The gateway calls a target
once more after a failure that may not happen twice, such as a timeout (see
`[retry]` in [the configuration guide](../../docs/configuration.md)), so a
run that meets such failures sends more requests than the counts below.

## What each run checks

### Groq

- the lists of models and voices;
- the errors for a wrong gateway key, an unknown model and a format Groq does
  not have, none of which reaches Groq;
- transcription with both Whisper models, as plain text, with a language, with
  a prompt, and with segment and word timings;
- the fallback of a chain whose first target has a key Groq rejects, and the
  error when there is no other target;
- speech with both Orpheus models, text long enough to be spoken in two
  pieces, and the report of a field Groq ignores;
- voices and languages: the alias `narrator` speaks English text through the
  chain `speak` and Arabic text through `speak-arabic`, with only `input`
  changed; a request with no `voice` gets the chain's `default_voice`;
  `alloy` is an alias; Hindi text, which no model of `gateway.toml` speaks,
  is refused with `unsupported_language`, and so is a `language` sent through
  the SDK's `extra_body`. Neither refusal reaches Groq.

One run makes about eighteen requests to Groq, two of them with the rejected
key.

### Deepgram

- the lists of models and of Aura-2's voices, with the language of each;
- Nova-3 transcription of the English, Hindi and Gujarati weather clips, each
  with its language;
- the language found by Deepgram for the English and the Hindi clip, sent
  without a language;
- the prompt `Priya Deshmukh, Ahmedabad`, sent as two key terms;
- segment and word timings of `en-long.wav`;
- the fallback of the chain `listen`, whose first target has a key Deepgram
  rejects;
- Aura-2 speech with the voice `thalia-en` in WAV, PCM, MP3, Opus and FLAC,
  and in WAV at a speed of 1.25;
- the alias `narrator` through the chain `speak`;
- a voice that is not one of Aura-2's (`troy`) and a speed of 2.0, both
  refused by the gateway without a request to Deepgram.

One run makes 16 requests to Deepgram: 9 transcriptions, one of them with the
rejected key, and 7 speech requests of 31 characters each. The 15 with your
key are billed against the signup credit: 44 seconds of Nova-3 audio, with the
key-term add-on on the 5 seconds of `en-names.wav`, and 217 characters of
Aura-2, about one cent in all at the prices of
[the page about Deepgram](../../docs/providers/deepgram.md).

### Gemini

- the lists of models and of the voices of the speech models;
- transcription of the English, Hindi and Gujarati weather clips, each with
  its language sent as a bare code (`en`, `hi`, `gu`);
- the prompt `Priya Deshmukh, Ahmedabad`, sent as custom vocabulary;
- word timings of `en-long.wav`;
- the fallback of the chain `listen`, whose first target has a key Google
  rejects;
- the alias `narrator` speaking English and Hindi text through
  `gemini-3.8-flash-tts`, and Gujarati text with no `voice` through
  `gemini-3.8-flash-lite-tts`: the script of the text chooses the chain;
- speech in PCM, and speech with instructions, which Gemini takes as a style;
- segments, a prompt with word timings, a speed and MP3, each refused without
  a request to Google.

One run makes 12 requests to Google: 7 transcriptions, one of them with the
rejected key, and 5 speech requests. On a key without billing they are free and
count against the free tier's rate limits, which Google sets for each model;
see the rate-limit page of AI Studio before the run. A rate-limit answer stops
the run: start it again with a wait before each check, such as
`--pause 20`. Google may use what a free key sends to improve its products
(see [the page about Gemini](../../docs/providers/gemini.md#free-tier-and-your-data)):
the run sends only the clips of `testdata/audio/` and the fixed sentences of
`checks_gemini.py`, which are public in this repository.

### Gnani

- the lists of models and of the 34 voices of `timbre-v3.0`;
- `prisma-v3.0` transcription of the English, Hindi and Gujarati weather
  clips, each with its language, and of the Hindi clip with `prisma-v2.5`;
- the Hindi clip sent without a language, which Gnani finds;
- the prompt `Priya Deshmukh, Ahmedabad`, sent as two key terms;
- the fallback of the chain `listen`, whose first target has a key Gnani
  rejects;
- `timbre-v3.0` speech with the voice `Avinash` in WAV, PCM, MP3 and Opus, in
  WAV at a speed of 1.2, and of Hindi text; `timbre-v2.5` speech with `Falak`;
- the alias `narrator` through the chain `speak`;
- segments, `prisma-v2.5` with no language, a voice that is not one of
  Timbre's (`troy`) and a speed of 1.5, each refused by the gateway without a
  request to Gnani.

Gnani allows one request a second, so run it with `--pause 1.2`. One run
makes 15 requests to Gnani: 7 transcriptions, one of them with the rejected
key, and 8 speech requests. The 14 with your key cost well under a rupee of
the signup credit at the prices of
[the page about Gnani](../../docs/providers/gnani.md).

### OpenAI

OpenAI serves speech to text only in speakmux, so the run has no speech.

- the model list, with `gpt-transcribe` and no other OpenAI model;
- `gpt-transcribe` transcription of the English and Hindi weather clips, each
  with its language;
- the Hindi clip sent without a language;
- the prompt `Priya Deshmukh, Ahmedabad`;
- the fallback of the chain `listen`, whose first target has a key OpenAI
  rejects;
- segments and word timings, each refused by the gateway without a request to
  OpenAI.

One run makes 6 transcription requests to OpenAI, one of them with the
rejected key. `gpt-transcribe` has no free tier, so the key's account needs a
paid balance; the 5 with your key cost under one cent at the price of
[the page about OpenAI](../../docs/providers/openai.md).

### Sarvam

This run has not been made against Sarvam yet.

- the lists of models, of the 222 voices of `bulbul:v4-flash` and of the 37 of
  `bulbul:v3`;
- `saaras:v4` transcription of the English, Hindi and Gujarati weather clips,
  each with its language, and of the Hindi clip with `saaras:v3`;
- the Hindi clip sent without a language, which Sarvam finds;
- the prompt `Priya Deshmukh, Ahmedabad`, sent as two key terms;
- word timings and segment timings of the English clip, one request for each;
- the fallback of the chain `listen`, whose first target has a key Sarvam
  rejects;
- `bulbul:v4-flash` speech with the voice `shubh_enhi_ads` in WAV, PCM, MP3,
  Opus and FLAC, in WAV at a speed of 1.5, and of Hindi text;
- the alias `narrator` through the chain `speak`, which speaks with
  `bulbul:v3`;
- words and segments in one request, words from `saaras:v3`, a voice that is
  not in the list (`troy`) and a speed of 2.5, each refused by the gateway
  without a request to Sarvam.

One run makes 18 requests to Sarvam: 10 transcriptions, one of them with the
rejected key, and 8 speech requests. The 17 with your key cost about one rupee
of the signup credit at the prices of
[the page about Sarvam](../../docs/providers/sarvam.md).

## Streamed speech

With `--stream` the script checks [streamed speech](../../docs/api.md#streamed-speech)
in place of the checks above, with the same configurations, for every provider
that speaks. The checks are in `checks_stream.py`:

- a short and a longer text as WAV, sent as they are made; the first sound of
  the longer one must come well before its last;
- a short text as events, up to `speech.audio.done`;
- a client that leaves after the first sound, which **Activity** shows as left
  by the client;
- a short text in every other format that streams;
- for Deepgram, Gnani and Sarvam, a text over the limit of one request, spoken in two
  calls as one WAV file.

Each answer must say how it comes in `X-Speakmux-Streamed`: `provider` for
Deepgram, Gemini, Gnani and Sarvam, `pieces` for Groq. The script prints when the first
and the last sound came.

| `--provider` | Checks | Characters spoken | About |
| --- | --- | --- | --- |
| `groq` | 4 | 1,118 | The free tier |
| `deepgram` | 9 | 3,798 | $0.11 |
| `gemini` | 5 | 1,418, 95 seconds of audio | $0.02, or the free tier |
| `gnani` | 7 | 3,642 | ₹7 |
| `sarvam` | 9 | 4,314 | ₹9 |

For `openai` it checks [the text of a clip as events](../../docs/api.md#the-text-as-it-is-found) in place
of speech: three clips, whose pieces must make up the whole text. They cost well under one cent.

## Live transcription

`live.py` checks [live transcription](../../docs/api.md#get-v1realtime) with Deepgram, Gemini, Gnani or OpenAI.
It needs the gateway started as for the checks above and `SPEAKMUX_E2E_GATEWAY_KEY`, and no package:

```sh
python scripts/e2e/live.py --provider deepgram
python scripts/e2e/live.py --provider gemini
python scripts/e2e/live.py --provider gnani
python scripts/e2e/live.py --provider openai
```

It sends clips at the speed of speech and prints when the first words came:

- a model that does not exist, which reaches no provider;
- an app that goes away after one second of speech;
- the English weather clip, with its phrase ended by the app; from Deepgram, Gemini and OpenAI words must come
  before they are settled;
- the Hindi clip with and without its language, and the Gujarati clip with it;
- two English clips with a pause after each, which the silences end; OpenAI finds no silences, so
  there the check is that a session which relies on them is refused;
- the fallback of a chain whose first target has a key the provider rejects.

`--words` prints the transcripts too. One run opens 7 sessions with your key and one with the rejected
one, and sends about 40 seconds of audio, which costs less than one cent, or about one cent with OpenAI. It takes about a minute.

`--long` checks one session that is longer than the provider allows, in place of the checks above: 11
minutes for Gemini, whose sessions end after 10, and 16 for Gnani, whose end after 15. The weather clip is
said again and again, and every round must come back, also around the moment the gateway goes on in a new
session. It runs for as long as it says and costs about $0.07 with Gemini and ₹6 with Gnani:

```sh
python scripts/e2e/live.py --provider gemini --long 11
python scripts/e2e/live.py --provider gnani --long 16
```

## Notes on the SDK

The SDK has no `language` field for speech: the Groq run sends it with
`extra_body={"language": "hi"}`, which the SDK merges into the JSON body. The
SDK requires `voice` as an argument; `voice=openai.omit` leaves it out of the
body, and `voice=None` sends `null`, which the gateway takes as not sent.


## Before the first run

For Groq, accept the terms of both Orpheus models in the Groq console, as
[the page about Groq](../../docs/providers/groq.md#accept-the-model-terms-first)
says. For Deepgram, Gemini, Gnani, OpenAI and Sarvam, get a key as
[the page about Deepgram](../../docs/providers/deepgram.md#get-a-key),
[the page about Gemini](../../docs/providers/gemini.md#get-a-key),
[the page about Gnani](../../docs/providers/gnani.md#get-a-key),
[the page about OpenAI](../../docs/providers/openai.md#get-a-key) and
[the page about Sarvam](../../docs/providers/sarvam.md#get-a-key) say.

Create a virtual environment outside the repository and install the SDK in it.
Run every command on this page in the root of the repository:

```sh
python -m venv ~/speakmux-e2e
. ~/speakmux-e2e/bin/activate
python -m pip install -r scripts/e2e/requirements.txt
```

On Windows, in PowerShell, the second line is
`& ~/speakmux-e2e/Scripts/Activate.ps1`.

## The environment variables

| Variable | Needed by | Value |
| --- | --- | --- |
| `GROQ_API_KEY`, `DEEPGRAM_API_KEY`, `GEMINI_API_KEY`, `GNANI_API_KEY`, `OPENAI_API_KEY` or `SARVAM_API_KEY` | The gateway | Your key of the provider of the run |
| `SPEAKMUX_E2E_REJECTED_KEY` | The gateway | Any text that is not a key of that provider, such as `not-a-real-key`. The provider must reject it |
| `SPEAKMUX_E2E_GATEWAY_KEY` | The gateway and the script | A key you make up for this run. Both need the same value |
| `SPEAKMUX_E2E_BASE_URL` | The script | Only when the gateway is not at `http://127.0.0.1:8471/v1`, the address every configuration of this folder sets |

Set them in the shell. Do not write a key in a file of the repository.

## Run it

Start the gateway in one terminal, with its three variables set and the
configuration of the provider:

```sh
cargo run -p speakmux -- serve --config scripts/e2e/gateway.toml
cargo run -p speakmux -- serve --config scripts/e2e/deepgram.toml
cargo run -p speakmux -- serve --config scripts/e2e/gemini.toml
cargo run -p speakmux -- serve --config scripts/e2e/gnani.toml
cargo run -p speakmux -- serve --config scripts/e2e/openai.toml
cargo run -p speakmux -- serve --config scripts/e2e/sarvam.toml
```

It logs `speakmux is listening` with its address. If the port is taken, the
gateway says so and stops: change `listen` in the configuration, and set
`SPEAKMUX_E2E_BASE_URL` to match.

Then run the script in a second terminal, with the virtual environment active
and `SPEAKMUX_E2E_GATEWAY_KEY` set, naming the same provider:

```sh
python scripts/e2e/openai_sdk.py
python scripts/e2e/openai_sdk.py --provider deepgram
python scripts/e2e/openai_sdk.py --provider gemini
python scripts/e2e/openai_sdk.py --provider gnani --pause 1.2
python scripts/e2e/openai_sdk.py --provider openai
python scripts/e2e/openai_sdk.py --provider sarvam
```

Add `--stream` for the checks of streamed speech, for example
`python scripts/e2e/openai_sdk.py --provider deepgram --stream`.

The script first checks that the server at the base URL is speakmux, and stops
if it is not. `--pause SECONDS` waits that long before each check. Stop the
gateway with Ctrl+C when the run is over. Run one provider at a time: every
configuration listens on the same address.

# The web page's playground and usage log

`dashboard.py` checks, on a live gateway, what the web page does with each
route: it signs in with the admin password, speaks a sentence through every
text-to-speech route and transcribes `testdata/audio/en-weather.wav` through
every speech-to-text route, all through the page's playground
(`/admin/api/playground/`). Then it checks that **Activity** shows each
request as answered, by the same service that answered, with an estimated
cost, and that **Usage** adds them up. A model with no price listed passes
and says so.

It uses the Python standard library only, so it needs no virtual environment,
and prints one line per check, `PASS` or `FAIL`, with no key, password or
cookie. It exits with 0 when every check passed and with 1 otherwise. One run
makes one request per route to the services those routes name.

## Run it

1. Start the gateway as above, built with the web page (`cargo xtask web`
   once). The first time, `serve` prints a setup link: open it and choose an
   admin password. The store, `scripts/e2e/speakmux.db`, is ignored by git.
2. In a second terminal, set the password and run the script:

   ```sh
   export SPEAKMUX_E2E_ADMIN_PASSWORD='the admin password'
   python scripts/e2e/dashboard.py
   ```

| Variable | Value |
| --- | --- |
| `SPEAKMUX_E2E_ADMIN_PASSWORD` | The admin password you chose. Required |
| `SPEAKMUX_E2E_ADMIN_URL` | Only when the gateway is not at `http://127.0.0.1:8471` |
| `SPEAKMUX_E2E_VOICE` | A voice to use for a route whose services list none |

## What to check by hand

After the script passes, open the page at `http://127.0.0.1:8471` and check:

- [ ] **Activity** lists the script's requests under **This page**, newest
      first, with the service, the model and a cost.
- [ ] **Usage** shows the same requests by service, by model and by day, and
      **Download as CSV** saves them.
- [ ] **Speak** plays a sentence through `speak`, and **Listen** returns the
      words of a sample clip through `listen`.
- [ ] **Health check** shows no problem with `gateway.toml`.
