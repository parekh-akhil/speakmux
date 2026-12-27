# 0007. Voices and languages

## Status

Accepted, 2026-12-16. Point 3 was changed on 2026-12-27, before the first release: `[language.scripts]` can name
14 more scripts, and every script that writes one large language stands for it by default, where only Devanagari and
Gujarati did. speakmux is for every language, and a text in Thai or Greek sent to an English voice is the same noise
as one in Hindi. Arabic and Cyrillic are left to the file, because each writes several large languages.
[configuration.md](../configuration.md#languagescripts) has the table.

This record replaces two sentences of [record 0006](0006-http-server-and-public-api.md):
the last paragraph of its Context, and its last point under Consequences. Both
say that a voice is passed on as written and a language only when the caller
sends one, until a later plan adds aliases and detection. This is that plan.
The rest of 0006 stands. This record extends point 5 of 0006: the log line of
a request gains the language, and the chain that ran when it is another than
the one the request named, and an answer may carry a
new header, `X-Speakmux-Language` (see points 3 and 5). It narrows point 7,
where `language` is named in `X-Speakmux-Ignored` (see point 3). It adds a
field to the answer of `GET /v1/audio/voices` (see point 1).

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
  A table must have a `default`. `default` is reserved: it is the fallback and
  never a language code. A plain voice stands for a table with only a
  `default`.
- An alias comes before a provider's own voice of the same name. So `alloy`
  can be an alias, and a client written for OpenAI works unchanged.
- An alias is looked up by its exact name. The case of a name counts, unlike
  the case of a language code (point 3).
- The voice a table gives is chosen by the language of the request (point 3:
  sent, found or default). The table is read by the lookup rule of point 3:
  the key for the whole code (`hi-IN`), else the key for its first part
  (`hi`). With no match, or with no language, the voice is `default`.
- A target that the alias has no voice for is refused before a call, as an
  unknown voice is today (`unsupported_capability`, with `param` set to
  `voice`), and the chain moves on. The name of an alias is never sent to a
  provider.
- The voice an alias gives is checked against the target's own voice list like
  any other voice. If the target lists its voices and the voice is not there,
  the target refuses it.
- The message of every refusal is fixed text. It repeats no alias, voice,
  language or text of the request, and no provider message.
- A name that is no alias is passed on as written, as today. This holds for a
  chain too.
- With `[voices] enabled = false` no name is an alias, and every voice is
  passed on as written. A `default_voice` (point 2) is then passed on as
  written as well.
- `GET /v1/audio/voices?model=` gains a field `aliases` beside `data`: the
  names of the aliases that have a voice, for any language, on at least one
  target of the `model`, sorted. For a chain these are its own targets and
  those of the chains in its `languages`, because a request can reach them.
  `data` stays as record 0006 (point 3) has it, with the targets of the named
  chain only. `aliases` is empty when aliases are off or none applies.
- An alias key must name a provider entry that exists. For a `provider/model`
  that is the part before the first `/`. A key that names none, and a language
  key of a table that is not a code (point 3), stop the start.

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

A text-to-speech chain may set `default_voice`, an alias or a provider's
voice. It is used when the request has no `voice`. A `voice` of `null` or none
counts as not sent. An empty or blank `voice` is not absent: it stays 400
`invalid_request`, as today. Without a `default_voice`, a missing `voice`
stays 400 `invalid_request`.

On a speech-to-text chain `default_voice` is an error when the file is loaded,
as there is no voice to choose.

A request that reaches a chain through `languages` (point 5) uses the
`default_voice` of that chain, or the first chain's when it has none.

A `provider/model` named directly is no chain and has no `default_voice`. A
request without `voice` to it is 400 `invalid_request`.

`default_voice` has no switch of its own. Left out, it is off.

The design put the default on each step. With aliases, one value for the chain
covers every target, so a step does not get one.

### 3. Language of a request

The language is the first of these that gives one:

1. the `language` of the request; an empty `language` counts as not sent;
2. for speech, the script of the text, when detection is on and finds one;
3. for speech, the chain's `default_language`;
4. none.

A speech-to-text chain has no `default_language`. Writing one is an error when
the file is loaded. Nothing is detected before a clip is transcribed, so for
speech to text only the `language` of the request gives a language.

```toml
[language]
detect = true                 # find the language of a text to speak
enforce = true                # refuse a target whose model does not list the language
min_share_percent = 20        # the least share of the letters a script needs

[language.scripts]
devanagari = "hi"
gujarati = "gu"
```

- A letter is a character with the Unicode property Alphabetic (in Rust,
  `char::is_alphabetic`), so the vowel signs of Devanagari and Gujarati count.
  Digits, spaces and punctuation are not letters. A letter belongs to the
  script that Unicode gives it. A letter of script Common or Inherited, or of a
  script that `[language.scripts]` does not name, counts in the total only.
- The share of a script is its letters against all letters of the text, of any
  script, Latin included. A script reaches `min_share_percent` when
  `letters_of_script * 100 >= min_share_percent * all_letters`, in whole
  numbers with no rounding. `min_share_percent` is a whole number from 1 to
  100. A text without letters has no script.
- Of the scripts in `[language.scripts]` that reach the share, the one with the
  most letters wins. With equal counts the first by name, in alphabetical
  order, wins. A threshold of 20 percent keeps a Hindi text with English
  product names Hindi.
- The known script names are `arabic`, `bengali`, `devanagari`, `gujarati`,
  `gurmukhi`, `kannada`, `malayalam`, `odia`, `tamil`, `telugu`. Only the two
  above are on by default. A `[language.scripts]` written in the file replaces
  the default, so a file that lists only `tamil` no longer finds Hindi.
  Written empty, no script is known, and detection never finds a language. A
  name that is not in the list stops the start.
- A language code in the configuration is parts joined by a single `-`, at
  most 35 characters in all. The first part is 2 to 8 ASCII letters. Each later
  part is 1 to 8 ASCII letters or digits. So there is no leading, trailing or
  double hyphen. A code of another form stops the start, wherever the
  configuration holds one: `default_language`, the values of
  `[language.scripts]`, the keys of `languages` and the language keys of an
  alias table.
- With `detect = false`, the `language` field, `default_language` and
  `languages` still work. Only the finding of a language from the text stops.
- A `language` sent by a client is not checked for form and is not refused for
  it. One that matches nothing selects nothing: no chain of `languages`
  (point 5), and in an alias table the `default` voice. A model that lists its
  languages may still refuse it (point 4).
- `X-Speakmux-Language` and the log show a language only when it has the form
  of a configuration code. Otherwise the header is left out, and the log line
  has `(language not shown)`. A secret pasted into the wrong field must not
  reach a header or a log. Record 0006 says the same for model names. The rule
  is a guess from the shape, not a proof: a short secret of 35 characters or
  fewer, made of parts of at most 8 letters and digits, has the form of a code
  and would be shown.
- A found language is handed to the adapter as a sent one is.
  `X-Speakmux-Ignored` names `language` only when the client sent it. Record
  0006 (point 7) named it whenever the adapter had no place for it.

Codes are matched in two ways, and case never counts in either. The rules
differ, because choosing a chain or a voice must be exact, and refusing a model
must not turn away a language it speaks in another variety.

| | Where | Rule | Examples |
| --- | --- | --- | --- |
| Lookup | The keys of `languages` and the language keys of an alias table | The key equal to the whole code of the request, else the key equal to its first part. The first part is taken from the request only | `hi-IN` finds `hi-IN`, else `hi`. `hi` does not find `hi-IN`. `hi-IN` does not find `hi-US` |
| Check | The `languages` of a model's manifest, when `enforce` is on (point 4) | Passes when the first parts are equal. The first part is taken from both sides | `hi` and `hi-IN` pass. `hi-IN` and `hi-US` pass. `hi` and `gu` do not |

Two keys of one table that differ only in case stop the start. An alias name is
the one thing here whose case counts (point 1).

The design's rule was one sentence: Devanagari is Hindi, Gujarati script is
Gujarati, otherwise the chain's default. The table keeps those two as the
default and lets a deployment change them. The share rule is new. Without it,
one Devanagari word in an English text would make the text Hindi.

### 4. Languages a model speaks

With `enforce` on, a target whose manifest lists `languages` is refused with
`unsupported_language` when the language of the request is known and the
check rule of point 3 does not pass it. This holds for both kinds of chain. A
model without a list is not checked, and an empty list is no list.

The refusal is made before a call, like the limits of record 0006 (point 6).
It is in the list of attempts with no time, and health and latency do not see
it. Whether the chain moves on is the `on_unsupported` switch of record 0005
(point 8), which also covers a voice that a target refuses (point 1). When
every target refuses, the request ends with 400 `unsupported_language`, and
`param` is `language`. When targets refuse for different reasons, the code is
the one record 0006 gives (point 4): that of the first refusal.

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
- `languages` is for both kinds of chain. The named chain must exist, be of
  the same kind, be another chain than the one that names it, and have no
  `languages` of its own, so there is one hop and no loop. Any of these
  failing stops the start.
- The key is found by the lookup rule of point 3. A language that finds no key,
  whether sent, found or default, runs the chain that was named in the request.
  `enforce` then holds for its targets: Hindi text to a chain whose `languages`
  names only `ar` still reaches the first chain's English model and is refused
  there.
- A request that finds a key runs through the named chain alone. If that fails,
  the first chain is not tried: it is the chain that does not speak the
  language.
- The language is settled once, on the first chain, before a chain is chosen.
  So the `default_language` of the first chain is the one that counts, and the
  named chain's own is not looked at.
- For speech to text, the `language` the client sends chooses (point 3).
- A `provider/model` named directly has no variants, no `default_voice` and no
  `default_language`. Aliases, detection and `enforce` hold for it.
- `languages`, like `default_voice` and `default_language`, has no switch of
  its own. Left out, it is off.
- An answer has `X-Speakmux-Language` when the request's chain was chosen and
  its language is known and may be shown (point 3). That holds for an error
  answer as for a success, and for speech to text as for speech. The value is
  written as the client sent it, or as the configuration has it for a language
  that was found or defaulted. The log line has the language, under the same
  condition. It names the chain that ran only when that is another chain than
  the one the request named: the line already has the model of the request.

### Errors when the file is loaded

The start is refused, with every problem of that stage as record 0006 (point 1)
says, for:

- a `min_share_percent` outside 1 to 100;
- an unknown script name in `[language.scripts]`;
- a language code of the wrong form in any setting (point 3), and two keys of
  one table that differ only in case;
- the key `default`, in any case, in the `languages` of a chain: the chain itself
  serves every other language;
- an alias table without a `default`;
- an alias key that names no provider entry;
- `default_voice` or `default_language` on a speech-to-text chain;
- a chain in `languages` that does not exist, is of the other kind, is the chain
  that names it, or has `languages` of its own.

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
- `default_voice`, `default_language` and `languages` have no switch. A file
  that leaves them out has none of their behaviour.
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
- Detection counts letters, and the scripts in the table are the only ones
  that can win. A text of digits and punctuation has no letters and gets no
  language from detection.
- There is no speech in Hindi or Gujarati from a provider yet. Detection and
  chains for these languages work, and the first real provider for them is
  later work. Arabic, which Groq speaks, is the language that can be tried
  against a real provider today.
- A `language` that a client sends is not checked for form. A wrong one costs
  the client the chain, the voice and the check it would have had. It is
  passed to the adapter as sent, but a value that is not shaped like a code is
  never shown in a header or a log line, which has `(language not shown)`. One
  that is shaped like a code is shown, so a short secret of that shape pasted
  there would be.
- A change to the aliases, the scripts or the chains takes effect when the
  server is started again, as all configuration does (record 0006, point 1).

## Not decided here

- The language retry of speech to text. It needs confidence and language
  detection marked `done` in a manifest.
- Finding a language from words, and choosing a language for each sentence.
- Speech in Hindi or Gujarati from a real provider.
