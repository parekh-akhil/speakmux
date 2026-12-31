# 0020. Voices made from a recording

## Status

Accepted, 2026-12-31. The owner chose Gnani as the first service that day.

## Context

speakmux should speak in the voice of someone who recorded a few seconds of speech, on the web page and in the API.
Hindi and Gujarati matter. Providers do this in two ways: some keep the voice in the account and give it a number
(Gemini, Sarvam), and one, Gnani, gives back a description of the voice and wants it with every request.

Compared on 2026-12-31, from the providers' own pages:

| Service | For | Against |
| --- | --- | --- |
| Gnani | Already in speakmux; keeps no voice in the account; ₹18 per 10,000 characters | Does not say which languages; access is turned on for each key |
| Gemini | The speaker's yes is a recording too; Hindi and Gujarati | Reported as not open in India in AI Studio; prices double on 2027-01-01 |
| Sarvam | Says Hindi and Gujarati | A beta, and speakmux has no Sarvam adapter yet |

No model for this computer was found that clones both languages under a licence that is clearly free to use.

## Decision

### 1. Gnani first, behind a trait that fits the others

`TtsProvider` has `cloning`, which says what recording is taken, and `clone_voice`, which gives back what the
provider needs to speak with the voice: Gnani's description now, a number elsewhere.

### 2. A request holds the name of a voice, never the voice

The gateway puts what the provider needs in the place of the name on the way out. So an app, a route and a voice
alias name a cloned voice as they name any other, and nothing personal is in the settings file or the log.

### 3. No voice without the speaker's yes

Whoever makes a voice says that the speaker agreed, on the page, in the command and in the API; without it nothing
is sent. Voice cloning is not in pass-through, which would go around that. speakmux cannot check that the yes is
true.

### 4. The recording is not kept

It is in memory for one request. What the provider gave is in `speakmux.db`, readable by its owner only, and is
written over when the voice is deleted.

### 5. Only the admin makes voices

An access key speaks with a cloned voice and cannot make one.

## Consequences

- Any app with an access key can speak with every cloned voice.
- What Gnani gave is not encrypted on the disk, as the keys of providers are not. A backup of `speakmux.db` holds it.
- A provider that keeps voices in the account will also need its voice deleted there, which the trait does not do yet.
- Making a voice is not in the usage log, because Gnani has not set a price for it.
- No capability in the manifests says who can clone yet; the list comes from the adapters.
