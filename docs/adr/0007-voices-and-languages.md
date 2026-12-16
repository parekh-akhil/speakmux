# 0007. Voices and languages

## Status

Accepted, 2026-12-16.

This record replaces two sentences of [record 0006](0006-http-server-and-public-api.md):
the last paragraph of its Context, and its last point under Consequences. Both
say that a voice is passed on as written and a language only when the caller
sends one, until a later plan adds aliases and detection. This is that plan.
The rest of 0006 stands. Where it speaks of `language` (point 7) this record
narrows it (see point 3), and it adds a field to the answer of
`GET /v1/audio/voices` (see point 1).

## Context

The design (section 5.1) promises voice aliases, a chain for each language and
language detection from the script of the text. None of it exists. Without it:

- A voice is the provider's own name. `alloy` works only where the provider has
  an `alloy`. A client written for OpenAI breaks. A chain of two providers
  cannot share one voice name either: the voice that one has, the other
  refuses. The voices of Groq differ even from model to model.
- A request with no `voice` is always a 400. A chain has nowhere to say what to
  use then.
- The language of a text has to be sent by the client. A Hindi text sent
  without one is spoken by whatever model comes first. An English-only model
  does not refuse it. It answers 200 with English-sounding noise.
- A model's manifest lists its languages, and nothing reads the list. The
  design (section 5.2) says as much.
- One chain serves every language. A deployment that speaks English with one
  provider and Arabic with another cannot say so.

The design left these open, and some of its answers do not hold up against the
code that now exists. Each departure is named where it comes up.

## Decision

### 1. Voice aliases

An alias is a name that stands for a voice of each target.

```toml
[voices]
enabled = true                # the default

[voices.aliases.narrator]
"groq/canopylabs/orpheus-v1-english" = "troy"
"groq/canopylabs/orpheus-arabic-saudi" = "abdullah"
"my_server" = { default = "anna", hi = "asha" }
```

- A key is a provider entry or a `provider/model`. The more specific one wins.
  Both forms are needed because the voices of Groq differ by model.
- A value is a voice, or a table with a `default` and voices for languages.
- An alias comes before a provider's own voice of the same name. So `alloy`
  can be an alias, and a client written for OpenAI works unchanged.
- An alias is looked up by its exact name.
- The voice for a language is looked up by the whole code of the language
  (`hi-IN`), then by its first part (`hi`), then `default`.
- A target that the alias has no voice for is refused before a call, as an
  unknown voice is today (`unsupported_capability`, with `param` set to
  `voice`), and the chain moves on. The name of an alias is never sent to a
  provider.
- The voice an alias gives is checked against the target's own voice list like
  any other voice. If the target lists its voices and the voice is not there,
  the target refuses it.
- A name that is no alias is passed on as written, as today. This holds for a
  chain too.
- With `[voices] enabled = false` no name is an alias, and every voice is
  passed on as written. A `default_voice` (point 2) is then passed on as
  written as well.
- `GET /v1/audio/voices?model=` gains a field `aliases` beside `data`: the
  names of the aliases that at least one target of the `model` has a voice
  for, sorted. `data` stays as record 0006 (point 3) has it. `aliases` is empty
  when aliases are off or none applies.

The design differs here in three ways.

- It mapped each alias to one voice per provider. A key may now be a
  `provider/model`, for the reason above.
- It let a step of a chain fix its own voice, and let a chain replace a voice
  that a target did not know with the step's default. That would answer in a
  voice the client did not ask for, and say nothing. The chain now passes the
  voice on as written, and the target that lacks it refuses.
- It said that `GET /v1/audio/voices?model=<chain>` returns the aliases, and
  that a `provider/model` returns the provider's voices. The voices of a chain
  are those of each of its targets, as record 0006 has built them, and that
  stays. The aliases are a separate field, `aliases`, so that a client can
  tell a name it may send from a voice a provider lists.

### 2. Default voice

A chain may set `default_voice`, an alias or a provider's voice. It is used
when the request has no `voice`. Without one, a missing `voice` stays 400
`invalid_request`.

A request that reaches a chain through `languages` (point 5) uses the
`default_voice` of that chain, or the first chain's when it has none.

The design put the default on each step. With aliases, one value for the chain
covers every target, so a step does not get one.

### 3. Language of a request

The language is the first of these that gives one:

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

- Detection counts letters only. Of the scripts in `[language.scripts]`, the
  one with the most letters wins if it reaches `min_share_percent`. With equal
  counts the first by name, in alphabetical order, wins. A low share keeps a
  Hindi text with English product names Hindi.
- The known script names are `arabic`, `bengali`, `devanagari`, `gujarati`,
  `gurmukhi`, `kannada`, `malayalam`, `odia`, `tamil`, `telugu`. Only the two
  above are on by default. Writing the table replaces the default.
- A language code in the configuration is parts joined by a single `-`, at
  most 35 characters in all. The first part is 2 to 8 ASCII letters. Each later
  part is 1 to 8 ASCII letters or digits. So there is no leading, trailing or
  double hyphen. A configuration with another code does not load.
- A `language` sent by a client is not checked for form and is not refused for
  it. One that matches nothing selects nothing: no chain of `languages`
  (point 5), no voice of an alias. It is refused only by a model that lists
  its languages (point 4).
- `X-Speakmux-Language` and the log show a language only when it has the form
  of a configuration code. Otherwise the header is left out, and the log line
  has the same stand-in the gateway uses for a model it does not show,
  `(model not shown)`. A secret pasted into the wrong field must not reach a
  header or a log. Record 0006 says the same for model names. The rule is a
  guess from the shape, not a proof: a short secret of 35 characters or fewer,
  made of parts of at most 8 letters and digits, has the form of a code and
  would be shown.
- Codes are compared without regard to case, first whole (`hi-IN`), then by the
  first part (`hi`). This holds for aliases, for `languages` and for the
  manifest lists.
- With `detect = false`, the `language` field, `default_language` and
  `languages` still work. Only the finding of a language from the text stops.
- A found language is handed to the adapter as a sent one is.
  `X-Speakmux-Ignored` names `language` only when the client sent it. Record
  0006 (point 7) named it whenever the adapter had no place for it.

The design's rule was one sentence: Devanagari is Hindi, Gujarati script is
Gujarati, otherwise the chain's default. The table keeps those two as the
default and lets a deployment change them. The share rule is new. Without it,
one Devanagari word in an English text would make the text Hindi.

### 4. Languages a model speaks

With `enforce` on, a target whose manifest lists `languages` is refused with
`unsupported_language` when the language of the request is known and not
listed. This holds for both kinds of chain. A model without a list is not
checked.

The refusal is made before a call, like the limits of record 0006 (point 6).
It is in the list of attempts with no time, and health and latency do not see
it. The chain moves on as record 0005 says for this code. When every target
refuses, the request ends with 400 `unsupported_language`, and `param` is
`language`.

This is on by default and changes today's behaviour. Hindi text sent to Groq's
English model now gets a clear error, not English-sounding noise with status
200. With `enforce = false` nothing is compared.

### 5. A chain for each language

```toml
[chains.speak]
kind = "tts"
default_voice = "narrator"
default_language = "en"

[chains.speak.languages]
ar = "speak_arabic"
```

- A language names another chain. It does not hold steps of its own. Every
  rule for chains then holds unchanged: deadline, steps, overrides and health.
  The design wrote of per-language variants of a chain, with steps of their
  own. Those would have needed a second copy of each of those rules.
- The named chain must exist, be of the same kind and have no `languages` of
  its own, so there is one hop and no loop.
- The request runs through the named chain alone. If that fails, the first
  chain is not tried: it is the chain that does not speak the language.
- The language is settled once, on the first chain, before a chain is chosen.
  So the `default_language` of the first chain is the one that counts, and the
  named chain's own is not looked at.
- For speech to text, the `language` the client sends chooses. Nothing is
  detected before the clip is transcribed.
- A `provider/model` named directly has no variants. Aliases, detection and
  `enforce` hold for it.
- The answer has `X-Speakmux-Language` with the language that was used, when
  there is one and it has the form of a code (point 3). The log line has the
  language, under the same condition, and the chain that ran.

## Options turned down

- **A chain replaces an unknown voice with its default** (the design). The
  speech would be in a voice nobody asked for, with status 200. A refusal that
  moves the chain on is visible in `X-Speakmux-Attempts`.
- **A default voice on each step.** With aliases one value covers every target.
  A value on each step is the same thing written several times, and it can
  disagree.
- **A provider's own voice before an alias.** `alloy` could then never be an
  alias where a provider has an `alloy`, and a client written for OpenAI would
  get a different voice by chance.
- **Aliases keyed by provider entry only.** The voices of Groq differ by model,
  so one name could not serve two of its models.
- **Variants that hold their own steps.** They would need their own deadline,
  overrides and health, or a statement of how they share the first chain's.
  A named chain gets all of it for nothing, and can be used on its own as a
  model.
- **Falling back to the first chain when the named chain fails.** The named
  chain exists because the first chain does not speak that language. Its
  answer would be in the wrong language.
- **Chains that name chains, to any depth.** A loop becomes possible, and
  needs a check. One hop covers every case that is wanted.
- **Detection off by default.** The client would still have to send the
  language every time, and a missing language would still be noise with status
  200.
- **`enforce` off by default.** It would keep the noise with status 200 that
  this record exists to end. A deployment that wants the old behaviour sets the
  switch.
- **A fixed list of scripts.** Which language a script means depends on the
  deployment. Devanagari is also Marathi.
- **Detection for speech to text.** The text does not exist before the clip is
  transcribed, and the clip is not decoded.

## Consequences

- A client written for OpenAI can keep sending `alloy`, `nova` and the rest,
  and the gateway turns each into the voice of the target that answers.
- A chain can speak in one voice name whatever provider answers, and says what
  to use when the client names none.
- A text in a known script reaches a model that lists its language, or is
  refused with a clear error. Where a model lists no languages, nothing is
  checked.
- A chain per language reuses every rule of chains. The cost is one more chain
  in the file for each language.
- Enforcement changes today's behaviour. A request that got 200 and the wrong
  speech now gets 400 `unsupported_language`. A configuration that wants the
  old behaviour sets `enforce = false`.
- A configuration without the new sections behaves as before, except for that
  and for detection, which is on. A text in Devanagari or Gujarati script now
  has a language, where before it had none.
- A script is not a language. Marathi and Nepali are written in Devanagari
  too, so they are found as Hindi. With `enforce` on, a model that lists `mr`
  and not `hi` refuses them. A client that knows the language sends
  `language`, which comes first.
- Hindi written in Latin letters is not found. Letters of the Latin alphabet
  tell nothing about the language, so such a text gets the chain's
  `default_language`, or none.
- Detection looks at letters of the scripts in the table, and nothing else.
  A text of digits and punctuation gets no language from it.
- There is no speech in Hindi or Gujarati from a provider yet. Detection and
  chains for these languages work, and the first real provider for them is
  later work. The live run uses Arabic, which Groq has.
- A `language` that a client sends is not checked for form. A wrong one costs
  the client the chain, the voice and the check it would have had. It is
  passed to the adapter as sent, but a value that is not shaped like a code is
  never shown in a header or a log line. One that is shaped like a code is
  shown, so a short secret of that shape pasted there would be.
- A change to the aliases, the scripts or the chains takes effect when the
  server is started again, as all configuration does (record 0006, point 1).

## Not decided here

- The language retry of speech to text. It needs confidence and language
  detection marked `done` in a manifest.
- Finding a language from words, and choosing a language for each sentence.
- Speech in Hindi or Gujarati from a real provider.
