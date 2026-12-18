# speakmux Milestone 2d (Voices and Languages) Implementation Plan

**Goal:** A client names one voice and one chain, and the gateway picks the right provider voice and the right targets for the language of the text. First, one speech request can no longer take about 100 times its size in memory.

**Architecture:** `speakmux-core` gains three small parts: voice aliases, language detection from the script of the text, and the choice of a chain by language. Each is pure, has its own switch and is tested alone. The engine asks the alias part for the voice of each target; the server asks the language parts which chain runs. `speakmux-server` reads the speech body without building a JSON tree. No new crate is expected.

**Spec:** `docs/design.md` sections 5.1 and 5.3, decision records 0005 and 0006, and decision record 0007, which Task 2 writes from the section "Decisions" below.

**Depends on:** pull request 7 (milestone 2c) merged.

## What was built differs from this plan

Decision record [0007](../adr/0007-voices-and-languages.md) states what was built. Where it and this
plan differ, the record holds. The differences:

- **Memory of a speech body.** The plan asked for a peak under 4 times the body. The measured bound is
  about 6 times: a body of long lists of small objects went from about 100 times its size to at most
  about 6, and the rest is ordinary copies of the text for a provider call. A body of 25 MiB can take
  about 150 MiB.
- **Defaults on speech chains only.** `default_voice` and `default_language` are refused on a
  speech-to-text chain. `languages` is for both kinds.
- **Lookup of a language.** A key is found by the whole code, else by its first part: `hi-IN` finds
  `hi`, and `hi` does not find `hi-IN`. A model's list is checked by the first parts, either way, so
  `hi-IN` passes a model that lists `hi-US`. `default` as a key of a chain's `languages` is refused.
- **Order of the checks.** A target checks the language before the voice, so text in a language the
  model does not speak is refused for the language, whatever the voice.
- **What is shown.** A `language` a client sends is shown in `X-Speakmux-Language` and the log only
  when it has the form of a code; the log shows `(language not shown)` otherwise. The header is on
  error answers too. The log line names the chain that ran only when it is another than the one the
  request named.
- **The voices endpoint** gains `aliases`, the sorted names of the aliases that have a voice on a
  target a request can reach. `data` is unchanged.
- **The report** prints chain and provider names as written, as it did before. An alias name and a
  voice are shown only when they do not look like a secret. `serve` checks a key for a whole provider
  entry only against the targets of chains, and a model named directly only against a key that names
  it.
- **The offline end-to-end test** is in `server_voices_end_to_end.rs`, beside `server_end_to_end.rs`,
  and uses Groq's own entry kind with its models, voices and languages. In the configuration of the
  live run, `[language.scripts]` names Devanagari and Gujarati as well as Arabic, because a table
  written in the file replaces the default one.

## Decisions

Points marked **(owner)** change or narrow the design and need the owner's approval with this plan.

### 1. Voice aliases

```toml
[voices]
enabled = true                # the default

[voices.aliases.narrator]
"groq/canopylabs/orpheus-v1-english" = "troy"
"groq/canopylabs/orpheus-arabic-saudi" = "abdullah"
"my_server" = { default = "anna", hi = "asha" }
```

- A key is a provider entry or a `provider/model`. The more specific one wins. Both forms are needed: the voices of Groq differ by model.
- A value is a voice, or a table with a `default` and voices for languages.
- An alias comes before a provider's own voice of the same name. So `alloy` can be an alias, and a client written for OpenAI works unchanged.
- A target the alias has no voice for is refused before a call, as an unknown voice is today, and the chain moves on. The name of an alias is never sent to a provider.
- A name that is no alias is passed on as written, as today, for a chain too. **(owner)** The design let a chain replace an unknown voice with its default; that would answer in a wrong voice without saying so.

### 2. Default voice

- A chain may set `default_voice`, an alias or a provider's voice. It is used when the request has no `voice`. Without one, a missing `voice` stays 400 `invalid_request`.
- **(owner)** The design put the default on each step. With aliases one value for the chain covers every target, so the step does not get one.

### 3. Language of a request

In this order:

1. the `language` of the request;
2. for speech, the script of the text, when detection is on and finds one;
3. the chain's `default_language`;
4. none.

```toml
[language]
detect = true                 # find the language of a text to speak
enforce = true                # refuse a target whose model does not list the language
min_share_percent = 20        # the least share of the letters a script needs

[language.scripts]
devanagari = "hi"
gujarati = "gu"
```

- Detection counts letters only. Of the scripts in `[language.scripts]`, the one with the most letters wins if it reaches `min_share_percent`. A low share keeps Hindi text with English product names Hindi.
- Known script names: `arabic`, `bengali`, `devanagari`, `gujarati`, `gurmukhi`, `kannada`, `malayalam`, `odia`, `tamil`, `telugu`. Only the two above are on by default. Writing the table replaces the default.
- A script is not a language. Marathi and Nepali are written in Devanagari too, and Hindi written in Latin letters is not found. A client that knows the language sends `language`.
- Codes are compared without regard to case, first whole (`hi-IN`), then by the first part (`hi`).
- A found language is handed to the adapter as a sent one is. `X-Speakmux-Ignored` names `language` only when the client sent it.

### 4. Languages a model speaks

With `enforce` on, a target whose manifest lists `languages` is refused with `unsupported_language` when the language of the request is known and not listed. This holds for both kinds of chain. A model without a list is not checked.

**(owner)** This is on by default and changes today's behaviour: Hindi text sent to Groq's English model now gets a clear error, not English-sounding noise with status 200.

### 5. A chain for each language

```toml
[chains.speak]
kind = "tts"
default_voice = "narrator"
default_language = "en"

[chains.speak.languages]
ar = "speak_arabic"
```

- **(owner)** A language names another chain. It does not hold steps of its own. Every rule for chains then holds unchanged: deadline, steps, overrides and health.
- The named chain must exist, be of the same kind and have no `languages` of its own, so there is one hop and no loop.
- The request runs through the named chain alone. If that fails, the first chain is not tried. Its `default_voice` is used, or the first chain's when it has none.
- For speech to text, the `language` the client sends chooses. Nothing is detected before the clip is transcribed.
- A `provider/model` named directly has no variants. Aliases, detection and `enforce` hold for it.
- The answer has `X-Speakmux-Language` with the language that was used, when there is one. The log line has the language and the chain that ran.

### Not in this plan

- The language retry of speech to text. It needs confidence and language detection as `done` in a manifest.
- Finding a language from words, and choosing a language for each sentence.
- Speech in Hindi or Gujarati from a real provider: the gateway has none yet. The live run uses Arabic, which Groq has.

## Global Constraints

Every constraint of the milestone 2c plan holds. In particular:

- Every behaviour has a switch, and a part that is off has no effect. A configuration without the new sections behaves as before, except for points 3 and 4.
- No alias value, text or provider message appears in an error. Messages are fixed.
- No real network or keys in tests.
- The full check list runs before every commit.

## Review Focus

1. Any body up to `max_request_bytes` takes memory in proportion to its size, with a small factor, whatever its shape. (Task 1)
2. Every body 2c accepted is still read the same, and every wrong field still gives the same error with the same `param`. (Task 1)
3. An alias name never reaches a provider, with aliases on. With them off, the name is passed on. (Task 5)
4. No request loops between chains, and no chain of the other kind runs. (Tasks 3, 6)
5. Detection is linear in the length of the text, never panics, and gives the same answer for the same text. (Task 4)
6. A refusal for language or voice makes no call, does not touch health, and lets the chain move on. (Tasks 4, 5)

---

### Task 1: Read a speech body without a JSON tree

**Files:** `crates/speakmux-server/src/tts.rs`, `tts/body.rs`; tests `server_tts_body.rs`; `docs/configuration.md`

- [ ] **Step 1: Write failing tests.** A counting allocator in a test binary of its own measures the peak for a 5 MiB body: a list of small objects in an unknown field, a list of numbers, the same in a known field, and deep nesting. The peak stays under 4 times the body. Pin today's answers first: every wrong type, `null`, a field written twice, `voice` as an object with more members, a body that is no object, broken JSON, a wrong `Content-Type`.
- [ ] **Step 2:** Implement a `serde` visitor that keeps the known fields and skips every other value with `IgnoredAny`. A known field of the wrong type is skipped the same way and remembered as wrong.
- [ ] **Step 3:** Replace the 2.5 GB warning in `docs/configuration.md` with what was measured.
- [ ] **Step 4:** Check list. **Commit** `fix(server): read a speech body without building a JSON tree`.

### Task 2: Decision record 0007

**Files:** `docs/adr/0007-voices-and-languages.md`, `docs/adr/README.md`

- [ ] Write the decisions above in the form of record 0006, with the options that were turned down and why. Status: accepted, with the date the owner approved this plan. **Commit** `docs: decision record 0007 on voices and languages`.

### Task 3: Configuration

**Files:** `crates/speakmux-core/src/config/` (new `voices.rs` and `language.rs`, and the chain fields); tests `config_voices.rs`, `config_language.rs`

**Produces:** `VoicesConfig`, `LanguageConfig`, `Script`, and `ChainConfig::{default_voice, default_language, languages}`.

- [ ] **Step 1: Write failing tests:** defaults; ranges; an alias key that names no provider entry; a table without `default`; an unknown script; a language code of the wrong form or written twice in another case; `languages` naming a missing chain, a chain of the other kind, the chain itself, or one that has `languages`; `default_voice` on a speech-to-text chain. Each error has its position and repeats no value that may be a secret.
- [ ] **Step 2:** Implement. **Step 3:** Check list. **Commit** `feat(core): settings for voices and languages`.

### Task 4: Detect a language, and check it against a model

**Files:** create `crates/speakmux-core/src/speech/script.rs`; modify `routing/limits.rs`; tests `speech_script.rs`, `routing_limits.rs`

**Produces:** `fn detect(text: &str, config: &LanguageConfig) -> Option<&str>`, and `Limits::languages`.

- [ ] **Step 1: Write failing tests:** Hindi, Gujarati, English, Hindi with English names at and around the share, digits and punctuation only, empty text, two scripts with equal counts (the first by name wins), combining marks, a script that is not configured. For the check: listed, not listed, `hi-IN` against `hi`, no list, no language, `enforce` off.
- [ ] **Step 2:** Implement with ranges of code points in a table. **Step 3:** Check list. **Commit** `feat(core): detect the language of a text and check it against the model`.

### Task 5: Voice aliases in the engine

**Files:** create `crates/speakmux-core/src/routing/voices.rs`; modify chain building and the speech call path; tests `routing_voices.rs`, `routing_engine_aliases.rs`

- [ ] **Step 1: Write failing tests:** the voice of `provider/model` before that of the entry; a voice for a language, then `default`; an alias named as a real voice; a target without a voice is refused, not called, and the next answers; a second target gets its own voice; every piece of a long text gets the same voice; aliases off.
- [ ] **Step 2:** Implement. The voice is found once for each written target, before its limits are checked, so a resolved voice is held to the target's own list. **Step 3:** Check list. **Commit** `feat(core): voice aliases`.

### Task 6: Choose the chain by language

**Files:** create `crates/speakmux-core/src/routing/language.rs`; tests `routing_language.rs`

**Produces:** a function that takes a chain's settings, the language sent and the text, and gives the language, where it came from, and the name of the chain to run.

- [ ] **Step 1: Write failing tests:** the order of point 3; whole code before first part; no match runs the named chain; speech to text by hint only; each switch off.
- [ ] **Step 2:** Implement. **Step 3:** Check list. **Commit** `feat(core): a chain for each language`.

### Task 7: The server

**Files:** `crates/speakmux-server/src/` (`tts.rs`, `stt.rs`, `voices.rs`, `headers.rs`, `log.rs`); tests `server_voices.rs`, `server_language.rs`

- [ ] **Step 1: Write failing tests:** a request without `voice`, with and without `default_voice`; `X-Speakmux-Language`; `X-Speakmux-Ignored` only for a language the client sent; 400 `unsupported_language` with `param` `language`, and a message that says when the language was found from the text; the log line; `GET /v1/audio/voices` with a new `aliases` field that lists the aliases at least one target can speak, and `data` unchanged.
- [ ] **Step 2:** Implement. **Step 3:** Check list. **Commit** `feat(server): voice aliases and languages in the public API`.

### Task 8: `check-config` and warnings at start

**Files:** `crates/speakmux/src/report*.rs`, `crates/speakmux-server/src/start.rs`, and their tests

- [ ] **Step 1: Write failing tests:** the report prints the new settings with their origin. It warns of a target in a chain that its `default_voice` alias does not cover, and of a chain for a language none of whose models lists that language. `serve` warns when an alias names a voice that is not in the list the provider gave. Warnings do not stop the start.
- [ ] **Step 2:** Implement. **Step 3:** Check list. **Commit** `feat(cli): report voices and languages`.

### Task 9: End to end, offline and live

**Files:** `crates/speakmux-server/tests/server_end_to_end.rs`, `scripts/e2e/`

- [ ] **Step 1:** Offline, over HTTP against replay servers: one alias and one chain speak two languages through two chains.
- [ ] **Step 2:** Live with the OpenAI Python SDK and Groq: alias `narrator` speaks English text through the English model and Arabic text through the Arabic model, with nothing but `input` changed; `voice="alloy"` works as an alias; Hindi text gets `unsupported_language`; every check of 2c passes again. Stop at the first rate-limit answer.
- [ ] **Step 3:** Check list. **Commit** `test: voices and languages end to end`.

### Task 10: Documentation

**Files:** `docs/api.md`, `docs/configuration.md`, `docs/routing.md`, `docs/design.md`, `README.md`, `CHANGELOG.md`, record 0007

- [ ] Document what was built, held to the code by the page tests. State the limits of detection in plain words. Record what differs from this plan at its top. **Commit** `docs: voices and languages`.
