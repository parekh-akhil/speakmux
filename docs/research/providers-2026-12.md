# Speech gateway: provider research (2026-12-10)

Research for a unified STT/TTS gateway (Rust core, React dashboard and playground). Figures were
read from vendor pricing and docs pages on 2026-12-10 unless marked UNVERIFIED. "≈" marks a
conversion, not a published rate. "Not found" for OpenAI compatibility means not found on the
pages read, not a confirmed absence.

Sections (numbered by topic, in the order the research finished): 1. Specialist speech vendors,
5. Local engines usable from Rust, 3. Indian-language and regional providers, 4. OAuth routes, free routes and prior art, 2. Big clouds and LLM platforms.

## 1. Specialist speech vendors

Gone or out of the market: PlayHT (site no longer resolves; reportedly acquired by Meta, primary
statement not found), LMNT (site says the service has ended), Hume Octave TTS (reportedly ended
2026-11-13; pricing and docs no longer list TTS), Resemble AI paid TTS (Chatterbox remains
MIT-licensed for self-hosting).

### STT (batch REST)

| Vendor | Batch REST | Free tier | Paid, batch | Auth and base URL | Hindi / Gujarati | OpenAI-compatible |
|---|---|---|---|---|---|---|
| Deepgram | Yes (Flux is streaming-only) | $200 credit, no expiry, no card | Nova-3 $0.0043/min mono, $0.0052 multilingual; Whisper Large $0.0048/min | `Authorization: Token <key>`; `https://api.deepgram.com/v1/listen` | Nova-3: hi yes, gu yes. Nova-2: hi yes, gu no | Not found |
| AssemblyAI | Yes: async, plus sync for files up to 20 min | $50 credit, no card | STT-3.7 $0.21/hr; Universal-2 $0.15/hr | `authorization: <key>` (no prefix); `https://api.assemblyai.com/v2/transcript` | STT-3.7: hi yes, gu no. Universal-2: hi yes, gu yes | STT only via OpenRouter |
| ElevenLabs Scribe | Yes | Free plan: 4.5 h batch, 2.5 h realtime; non-commercial only | $0.20/hr | `xi-api-key`; `https://api.elevenlabs.io/v1/speech-to-text` | hi yes, gu yes | Not found |
| Cartesia (ink-whisper / "Ink-2") | Yes | 20K credits/month, non-commercial | 3 credits/sec; $0.40/hr on Scale; subscription-only | `Authorization: Bearer sk_car_...` plus `Cartesia-Version`; `https://api.cartesia.ai/stt` | hi yes, gu yes | Not found |
| Speechmatics | Yes | $100 one-time credit, 12 months, no card | $0.24/hr (Melia 1) to $0.75/hr (Enhanced) | `Authorization: Bearer`; `eu1.asr.api.speechmatics.com` (regional) | hi yes, gu not listed | Not found |
| Rev.ai | Yes | Credits equal to 5 h of Reverb | Reverb English $0.20/hr; other languages $0.30/hr; Whisper Large $0.005/min | `Authorization: Bearer`; `https://api.rev.ai/speechtotext/v1/jobs` | UNVERIFIED | Not found |
| Gladia | Yes | €50 one-time credit, 1 year | Solaria-3 €0.17/hr; Solaria-1 €0.28/hr | `x-gladia-key`; `https://api.gladia.io/v2/pre-recorded` | Solaria-1: hi yes, gu yes. Solaria-3: neither | Not found |
| Soniox | Yes | None listed | $0.10/hr async, $0.12/hr realtime | `Authorization: Bearer`; `https://api.soniox.com/v1/transcriptions` | hi yes, gu yes | Not found |
| Inworld STT-1 | Yes | Up to 400 min on the On-Demand plan | $0.15/hr; $0.10 on paid plans | `Authorization: Basic <base64>`; `https://api.inworld.ai/stt/v1/transcribe` | hi yes, gu no | TTS only |
| Fish Audio | Yes | Possible one-time credit, amount unstated | transcribe-2-pro $0.16/hr ($0.06 promo to 2026-12-31) | `https://api.fish.audio`; auth header UNVERIFIED | UNVERIFIED | Not found |
| Murf (Finch-Indic) | Yes | UNVERIFIED | $0.12/hr | `api-key`; `api.murf.ai` | hi yes, gu yes | Not found |
| Async | Yes | $0.10 credit plus 10 min, no card | $0.50/hr | `X-Api-Key`; `https://api.async.com` | hi yes, gu no | Not found |
| Rime | No REST (WebSocket and gRPC only) | $50 usage/month, recurring, no card | $0.002/min | `Authorization: Bearer`; `wss://stt.api.rime.ai/ws` | hi yes, gu no | Not found |
| Sarvam | Yes; sync for clips of about 30 s or less, batch for longer | ₹100 signup credit | ₹0.49/min | `api-subscription-key`; `https://api.sarvam.ai/speech-to-text` | hi yes, gu yes | Not found |

### TTS (batch REST)

| Vendor | REST | Free tier | Paid per 1M chars | Auth and base URL | Hindi / Gujarati | OpenAI-compatible |
|---|---|---|---|---|---|---|
| Deepgram Aura-2 | Yes | Same $200 credit | $30 (Aura-1 $15) | `Authorization: Token`; `https://api.deepgram.com/v1/speak` | hi no, gu no | Not found |
| AssemblyAI TTS | Yes | Same $50 credit | $15 | `Authorization: <key>`; `https://tts.us.assemblyai.com/v1/speech` | hi yes, gu no | Yes |
| ElevenLabs | Yes | 10K chars (v4/v3/Multilingual v2) or 20K (Flash); non-commercial | Flash $40; Multilingual v2 and v3 $80 | `xi-api-key`; `https://api.elevenlabs.io` | v3/v4: hi yes, gu yes. Flash v2.5: hi yes, gu no | Not found |
| Cartesia Sonic 3.6 | Yes (`/tts/bytes`) | 20K credits/month, non-commercial | Subscription-only ($5/100K, $49/1.25M, $299/8M); overage $38 to $65 | Bearer plus `Cartesia-Version`; `https://api.cartesia.ai/tts/bytes` | hi yes, gu yes | Not found |
| Speechmatics | Yes (preview host) | First 1M chars free | $11 | Bearer; `https://preview.tts.speechmatics.com/generate/<voice>` | English only | Not found |
| Soniox | Yes (`POST /tts`) | None listed | Token-based, ≈$0.70 per generated hour | Bearer; host UNVERIFIED | hi yes, gu yes | Not found |
| Rime | Yes | $50 usage/month, recurring, no card | Mist v3 ≈$30, Coda v2 ≈$50 (billed per minute) | Bearer; `https://mist.api.rime.ai/`, `https://coda.api.rime.ai/` | hi yes, gu no | Not found |
| Neuphonic | SSE only (`POST /sse/speak/{lang}`) | 25K chars/month; commercial licence from the $5 plan | Subscription-only, ≈$17 to $20 | `X-API-KEY`; `https://api.neuphonic.com` | hi yes, gu no | Not found |
| Speechify | Yes | 500K chars/month, commercial use allowed | $10 to $15 by plan | Bearer; `https://api.speechify.ai/v1/audio/speech` | UNVERIFIED | No |
| Inworld TTS-2 | Yes | Up to 70 min | TTS-2 $25, Flash $15 on demand | Basic; `https://api.inworld.ai/tts/v1/voice` | hi tier 1, gu tier 2 | Yes (`/v1/audio/speech`) |
| Fish Audio S3 Pro | Yes (`/v1/tts`) | `s3-pro-free` model at $0 under fair use; commercial terms unstated | $15 per 1M UTF-8 bytes (≈$45 per 1M Indic chars) | `https://api.fish.audio`; auth header UNVERIFIED | hi tier 1, gu tier 4 | Not found |
| Murf Gen3/Falcon | Yes | 100K chars, one-time | UNVERIFIED | `api-key`; `https://api.murf.ai/v1/speech/generate` | UNVERIFIED | Not found |
| Unreal Speech | Yes | 250K chars; period unstated | ≈$12 to $16 (plans) | `Authorization: Bearer`; `https://api.v7.unrealspeech.com` | UNVERIFIED | Not found |
| Async | Yes | $0.10 credit plus 10 min | $0.50 per audio hour (Flash), $1.00 (Pro) | `X-Api-Key`; `https://api.async.com/text_to_speech` | hi yes, gu no | Not found |
| Sarvam Bulbul | Yes | ₹100 credit | ₹2,000 (v4-flash), ₹3,000 (v3) | `api-subscription-key`; `https://api.sarvam.ai/text-to-speech` | hi yes, gu yes | Not found |

### Notes

- Gujarati is the narrow constraint. STT: Deepgram Nova-3, AssemblyAI Universal-2, ElevenLabs
  Scribe, Cartesia, Gladia Solaria-1, Soniox, Murf Finch-Indic, Sarvam. TTS: ElevenLabs v3/v4,
  Cartesia Sonic 3.6, Soniox, Inworld (tier 2), Fish (tier 4), Sarvam.
- Free tiers that bar commercial use: ElevenLabs, Cartesia, Neuphonic. Speechify's allows it.
- Recurring free quotas: Rime ($50/month), Speechify (500K chars/month), Cartesia (20K
  credits/month), Neuphonic (25K chars/month), Fish (`s3-pro-free`). Most others are one-time.
- Gateway and resale terms: Deepgram §2.4(d) forbids reselling or making the service available
  stand-alone; ElevenLabs' licence is non-sublicensable. Bring-your-own-key is the safe design; a
  hosted gateway on a shared key is not. Other vendors' terms were not checked.
- Quirks: Rime STT has no REST endpoint; Neuphonic TTS is SSE only; AssemblyAI bills streaming by
  connection time; Gladia's pricing page and docs disagree on Solaria-3 language count.

### Sources

deepgram.com/pricing, assemblyai.com/pricing, elevenlabs.io/pricing/api, cartesia.ai/pricing,
speechmatics.com/pricing, rev.ai/pricing, gladia.io/pricing, soniox.com/pricing, rime.ai/pricing,
neuphonic.com/pricing, speechify.ai/pricing, inworld.ai/pricing,
docs.fish.audio/developer-guide/models-pricing/pricing-and-rate-limits,
murf.ai/api/docs/resources/faq.md, unrealspeech.com/pricing,
docs.async.com/billing-pricing-2243956m0.md, sarvam.ai/api-pricing, hume.ai/pricing,
resemble.ai/chatterbox, lmnt.com/pricing, deepgram.com/terms, elevenlabs.io/terms-of-use

## 5. Local engines usable from Rust

Recommendation: the official `sherpa-onnx` crate, statically linked, as the single engine for
local STT and TTS. Hindi is covered on both sides. Gujarati TTS has no clean answer.

| Option | Latest release | Licence (code / weights) | Linking and build | Size | CPU speed | Hindi / Gujarati |
|---|---|---|---|---|---|---|
| sherpa-onnx (official crate) | 2.0.4, 2026-12-09 | Apache-2.0 / per model | Static by default; prebuilt libs fetched at build for Linux x64/aarch64, macOS x64/arm64, Windows x64/arm64; musl UNVERIFIED | static lib ~25 MB | Piper medium RTF 0.35, Kokoro RTF 3.2 on a Pi 4 | STT: Whisper incl. turbo. TTS: Hindi via Supertonic 3 and Piper voices; Gujarati not listed |
| sherpa-rs (third-party) | 0.6.8, 2025-10-05 | MIT | Superseded by the official crate | | | |
| whisper-rs | 0.16.0, 2026-03-12 | Unlicense / MIT | Compiles whisper.cpp; needs a C++ toolchain per target; static linking UNVERIFIED | turbo 1.62 GB, q5 574 MB | UNVERIFIED | Whisper languages |
| transcribe-rs | 0.3.12, 2026-10-02 | MIT / per model | `onnx` (ort) and `whisper-cpp` features | per model | Parakeet int8 ~20x real time on Zen 3 | Parakeet v3 is 25 European languages; neither |
| ort + Kokoro (Kokoros, kokoroxide) | ort 2.0.0-rc.15, no stable release | MIT/Apache / Apache-2.0 | Needs `espeak-rs` (GPL-3+) | 310 MB + 26 MB voices | slow on ARM | Hindi graded C; no Gujarati |
| Piper / piper-rs | piper1-gpl 1.9.0, 2026-12-03 | GPL-3.0 / per voice | piper-rs bundles espeak-rs | | fast | hi_IN and gu_IN voices exist |
| candle | 0.11.1, 2026-10-31 | MIT/Apache | Pure Rust | | none published | Whisper example lacks turbo; TTS models are large |
| Supertonic 3 | 2026-04-29; upstream archived 2026-09-09 | MIT / OpenRAIL-M | ONNX, no espeak | ~99M params | none published | Hindi yes, Gujarati no |
| KittenTTS 2 | no tagged release | Apache-2.0 / Stellon Labs Community License | ONNX | 8-83 MB | "real time on CPU" | Hindi listed; Gujarati UNVERIFIED |
| MMS-TTS guj/hin | | CC-BY-NC 4.0 | VITS; sherpa documents a conversion | 36M params | UNVERIFIED | Both |
| Indic Parler-TTS | | Apache-2.0, gated | Python only | 0.9B params | none | Both |
| IndicConformer 600M | | MIT, gated | Python only | 600M params | UNVERIFIED | Both |

### Notes

- STT: sherpa-onnx gives Whisper (tiny to large-v3, turbo, distil), Parakeet, Moonshine,
  SenseVoice, Zipformer and VAD in one crate. Use Whisper turbo for Hindi and Gujarati; Gujarati
  accuracy is expected to be weak (not measured).
- TTS: Supertonic 3 for Hindi (31 languages, 24 kHz). English via Kokoro, Kitten or Piper with
  the shipped lexicons.
- sherpa-onnx 2.0 removed espeak-ng (PR #4055) to stay free of GPL. Voices that relied on it now
  need a `lexicon.txt` or caller-supplied phonemes. Treat Piper hi_IN and gu_IN as not working out
  of the box in 2.x (not tested).
- piper-rs, Kokoros and kokoroxide link espeak-ng, which would make the combined binary GPL-3.
  Keep them out of the core.
- Gujarati TTS options, none clean: (1) MMS-TTS `guj` through sherpa VITS, non-commercial weights,
  opt-in download; (2) Piper `gu_IN` with phonemes from a separate espeak-ng process; (3) Indic
  Parler-TTS as a Python sidecar.
- Model weights have their own licences (OpenRAIL-M, CC-BY-NC, CC BY-SA). Do not bundle; download
  on first use with a licence notice. The download manager has to be built; sherpa does not fetch
  models.
- `sherpa-onnx-sys` downloads prebuilt archives at build time; set `SHERPA_ONNX_ARCHIVE_DIR` or
  `SHERPA_ONNX_LIB_DIR` for offline or CI builds. Pin the exact version: 2.0 was a breaking
  release six weeks ago.
- Do not mix `ort` and static sherpa-onnx in one binary (inferred, untested).
- Feature flags: `local-speech` on in the default release build; a lite build with
  `--no-default-features` for cloud only; anything GPL ships as a separate helper executable.

### Sources

crates.io/crates/sherpa-onnx, github.com/k2-fsa/sherpa-onnx (PR 4055, issues 3731 and 4257,
release v2.0.0, rust-api-examples), k2-fsa.github.io/sherpa/onnx/tts, crates.io/crates/whisper-rs,
github.com/cjpais/transcribe-rs, crates.io/crates/ort, github.com/lucasjinreal/Kokoros,
github.com/OHF-Voice/piper1-gpl, github.com/thewh1teagle/piper-rs, github.com/huggingface/candle,
huggingface.co/Supertone/supertonic-3, github.com/KittenML/KittenTTS,
huggingface.co/facebook/mms-tts-guj, huggingface.co/ai4bharat/indic-parler-tts,
huggingface.co/ai4bharat/indic-conformer-600m-multilingual

## 3. Indian-language and regional providers

"Derived" means a converted unit. Prices exclude tax.

### STT

| Provider | Model / plain REST | Free tier | Paid price | Auth and base URL | hi / gu / code-mix |
|---|---|---|---|---|---|
| Sarvam | `saaras:v4`; `POST /speech-to-text` for clips under ~30 s; batch API for longer | ₹100 one-time, no expiry | ₹0.49/min (₹29.4/h derived) | `api-subscription-key`; `https://api.sarvam.ai` | yes / yes / yes (`mode=codemix`) |
| Gnani Vachana | `prisma-v3.0`, `prisma-v2.5`; `POST /stt/v3`, max 30 s | 5,000 credits (= ₹5,000) on signup; 1 req/s | ₹20/h | `X-API-Key-ID`; `https://api.vachana.ai` | yes / yes / yes (`format=codemix`) |
| Krutrim (Bhashik) | `/languagelabs/transcribe/upload` (short), `/transcribe/lf/upload` (async) | UNVERIFIED | ₹24/h | `Authorization: Bearer <JWT>`; `https://cloud.olakrutrim.com/api/v1` | yes / yes / not listed |
| Smallest.ai | `pulse`; `POST /waves/v1/stt/?model=pulse` | Amount UNVERIFIED | $0.003/min pre-recorded ($0.18/h derived) | `Authorization: Bearer`; `https://api.smallest.ai` (India region: `api.india.smallest.ai`) | yes / yes (India region only) / yes |
| Reverie | `POST https://revapi.reverieinc.com/` | 5 h file + 5 h streaming, 1-year expiry | Not published; sales activates plans | `REV-API-KEY`, `REV-APP-ID`, `REV-APPNAME: stt_file` | yes / UNVERIFIED / UNVERIFIED |
| Bhashini (ULCA) | Two calls: pipeline config, then compute | Free, proof-of-concept only | Production: contact Bhashini | `userID` + `ulcaApiKey` to the config endpoint; compute header returned by config | UNVERIFIED |
| YourVoic | `cipher-fast`, `cipher-max`, `lucid-*`; `POST /api/v1/stt/transcribe` | 2,500 credits/month recurring, no card; STT on free tier UNVERIFIED | 2-3 credits/s; about ₹96/h at the Basic plan (derived) | `X-API-Key`; `https://yourvoic.com/api/v1` | yes / yes / UNVERIFIED |
| Murf | `finch_indic_1.0`; `POST /v1/transcription/speech-to-text` | UNVERIFIED | Not found here ($0.12/hr per section 1) | `api-key`; `https://global.api.murf.ai` or `https://in.api.murf.ai` | yes / yes / yes |
| CAMB.ai | `POST https://client.camb.ai/apis/transcribe`; async, poll | 20K one-time credits (~26 API min) | Plan quotas only | `x-api-key` | UNVERIFIED |
| Alibaba Model Studio | `qwen3-asr-flash` (max 5 min); `fun-asr`, `paraformer-v2` async | 36,000 s per model, Singapore only, 90 days | $0.126/h | `Authorization: Bearer <DASHSCOPE_API_KEY>`; workspace-specific host | UNVERIFIED |
| Volcengine (Doubao) | File recognition 2.0 | UNVERIFIED | ¥0.8/h | UNVERIFIED | UNVERIFIED |
| iFlytek (global) | Short Form ASR | 100,000 calls over 3 months | $1.40 per 1,000 calls | HMAC-SHA256 signed param | UNVERIFIED |
| Yandex SpeechKit | Sync, async | None found | $0.32/h (derived) | `Authorization: Api-Key` or `Bearer <IAM>` | No Hindi |
| Naver CLOVA Speech | Short and long form | UNVERIFIED | UNVERIFIED | UNVERIFIED | ko/en/ja/zh only |

### TTS

| Provider | Model / plain REST | Free tier | Paid price | Auth | hi / gu / code-mix |
|---|---|---|---|---|---|
| Sarvam | `bulbul:v4-flash`, `bulbul:v3`; `POST /text-to-speech`, max 2,500 chars | Same ₹100 | ₹2,000-3,000 per 1M chars | As STT | yes / yes / yes |
| Gnani Vachana | `timbre-v3.0`, `timbre-v2.5`; `POST /api/v1/tts/inference`, max 2,048 chars | Same 5,000 credits | ₹1,800 per 1M chars | As STT | yes / yes / `hi-en` code listed |
| Krutrim | `/languagelabs/tts` | UNVERIFIED | ₹266 per 1M chars | As STT | yes / yes / not listed |
| Smallest.ai | Lightning v3.1, v3.1 Pro; `POST /waves/v1/tts`; 250 chars per request | As STT | $17.5 / $19.5 per 1M chars | Bearer | yes / yes / yes |
| Reverie | `POST https://revapi.reverieinc.com/` | 10,000 chars, 1-year expiry | Not published | `REV-APPNAME: tts` plus keys | yes / UNVERIFIED / UNVERIFIED |
| Bhashini | TTS pipeline | As STT | As STT | As STT | UNVERIFIED |
| YourVoic | `aura-prime`, Max, Lite; `POST /api/v1/tts/generate` | 2,500 credits/month | about ₹6,700-13,300 per 1M (derived) | `X-API-Key` | yes / yes / UNVERIFIED |
| Dubverse | `neo.one`, `candy.two`; `POST https://audio.dubverse.ai/api/tts` | 5,000 chars | $0.08/1k (neo.one), $0.25/1k (candy.two) | `X-API-Key` | UNVERIFIED |
| Murf | Falcon 2.1 (`/v1/speech/stream`), Gen3 | UNVERIFIED | Falcon $10 per 1M | `api-key` | yes / UNVERIFIED / yes |
| CAMB.ai | `mars-flash`, `mars-pro`; `POST https://client.camb.ai/apis/tts-stream`; 500 chars per request | 20K one-time credits | $5/month for 71k chars up to $900/month for 9.6M | `x-api-key` | yes / yes / UNVERIFIED |
| Narakeet | `https://api.narakeet.com/text-to-speech/{mp3,m4a,wav}` | No API on free accounts | $0.20/min at the $6 pack | `x-api-key` | 20 Hindi voices / 4 Gujarati |
| Alibaba | `qwen3-tts-flash`, `cosyvoice-v3-flash`, `cosyvoice-v3-plus` | 10,000 chars per model, Singapore only, 90 days | $10 / $13 / $26 per 1M chars | As STT | UNVERIFIED |
| Volcengine | Doubao TTS 2.0 | UNVERIFIED | ¥3 per 10k chars | UNVERIFIED | UNVERIFIED |
| iFlytek | Online TTS (stream interface, not plain REST) | Shared 100,000 calls | $1.40 per 1,000 calls | HMAC-SHA256 | UNVERIFIED |
| Yandex | API v1, v3 | None found | v1 $11 per 1M chars | As STT | Hindi UNVERIFIED |

### Notes

- Self-serve with a published price: Sarvam, Gnani Vachana, Smallest, Krutrim, YourVoic, Dubverse,
  Murf, CAMB, Narakeet, Alibaba, Yandex, iFlytek. Signup friction (Indian phone, KYC) UNVERIFIED.
- Sales-gated or restricted: Reverie (paid plans via form), Bhashini (proof-of-concept only).
- Best free options for Hindi and Gujarati: Gnani's ₹5,000 credit is the largest (about 250 h of
  STT or 2.7M TTS chars at list price). YourVoic is the only recurring free quota, and small.
  Sarvam's ₹100 covers about 3.4 h of STT or 50k chars.
- Cheapest paid: Krutrim TTS (₹266 per 1M chars), Gnani STT (₹20/h).
- AI4Bharat IndicConformer and Indic Parler-TTS are not hosted by any inference provider;
  self-host only.
- Resale terms: Sarvam bars reselling, hosted-service offering and credential sharing. Smallest
  bars resale and use for the benefit of third parties. Bhashini is proof-of-concept only.
  Bring-your-own-key is a different posture from reselling, but that is our reading, not the
  vendors'.
- Per-request limits the gateway must chunk around: Smallest TTS 250 chars, CAMB 500, Gnani 2,048,
  Sarvam 2,500; Sarvam and Gnani sync STT about 30 s.
- Conflicts: YourVoic's consumer plan page (1,000 chars/month, no STT) and API plan page (2,500
  credits/month) differ. Murf's pricing page did not render. Zoho: no public speech API found.
  Lovo: nothing verified.

### Sources

sarvam.ai/api-pricing, docs.sarvam.ai, sarvam.ai/terms-of-service, docs.gnani.ai (introduction,
limits-and-billing, STT, TTS), docs.cloud.olakrutrim.com, smallest.ai/pricing, docs.smallest.ai,
smallest.ai/terms-of-service, docs.reverieinc.com, bhashini.gitbook.io/bhashini-apis,
yourvoic.com/pricing, yourvoic.com/api/docs, docs.dubverse.ai, murf.ai/api/docs, camb.ai/pricing,
docs.camb.ai, narakeet.com/docs, alibabacloud.com/help/en/model-studio, docs.volcengine.com,
global.xfyun.cn/doc, aistudio.yandex.ru/docs/en/speechkit, guide.ncloud-docs.com

## 4. OAuth routes, unofficial free routes, prior art

Headline: 9router already ships `/v1/audio/transcriptions`, `/v1/audio/speech` and
`/v1/audio/voices`, including a ChatGPT-login (Codex OAuth) transcription route. Routing speech
behind one API is not new; the open gap is narrower (see Gap).

### Subscription and OAuth logins

| Login | Speech with that token? | Evidence | Terms and enforcement |
|---|---|---|---|
| OpenAI Codex / ChatGPT login | STT yes, via the internal `chatgpt.com/backend-api/transcribe`. No TTS endpoint found. | Codex CLI calls `{base}/transcribe`. 9router added `cx/transcribe` on 2026-10-23: 25 MiB, 120 s, json/text only, no language, prompt or timestamps. | OpenAI's sanctioned "Sign in with ChatGPT" flow allows only `/v1/models` and `/v1/responses`, says the transcription API is not supported, and says not to call `backend-api` endpoints. The route is outside the sanctioned flow. Bans: none found (UNVERIFIED). |
| xAI Grok Build OAuth | STT and TTS yes, in OmniRoute and CLIProxyAPI. 9router needs an xAI API key for speech. | OmniRoute `docs/providers/grok-cli-media.md`; CLIProxyAPI `openai_speech_handlers.go`. | Not checked. |
| Google Antigravity | Unknown. No STT/TTS endpoint; audio input to a multimodal model is plausible but untested. | 9router lists Antigravity as LLM, image and web search only. | Terms section 6 prohibits using its OAuth tokens in third-party software or as a raw model proxy. Many 2026 forum reports of 403 suspensions. |
| Gemini CLI (Google login) | Unknown. 9router's Gemini speech needs an AI Studio API key. | 9router `gemini-cli.js`, `gemini.js`. | Forum reports of suspensions; terms text not fetched. |
| GitHub Copilot | No | 9router `github.js`: LLM and embedding only. | Not fetched. |
| Claude Code login | No; Anthropic has no STT/TTS route. | 9router `claude.js`. | OAuth is "intended exclusively" for Claude Code and Anthropic apps; third-party routing is not permitted and has been enforced during 2026. |
| Qwen Code | No; free OAuth tier discontinued 2026-04-15. | 9router README. | |
| Kiro, iFlow, Cursor | No | 9router registry files. | Not checked. |

What 9router proxies today. STT: OpenAI, Groq, Gemini, Deepgram, AssemblyAI, NVIDIA, HuggingFace,
xAI, self-hosted, Codex OAuth. TTS: OpenAI, ElevenLabs, Gemini, xAI, MiniMax, OpenRouter, Xiaomi
MiMo, Cartesia, PlayHT, Fish Audio, Inworld, AWS Polly, Coqui, Tortoise, Ollama, self-hosted,
local device, plus keyless Edge TTS and Google TTS.

### Unofficial free routes

| Route | Status | Limits | Standing |
|---|---|---|---|
| edge-tts (rany2) | Maintained; v7.4.2 on 2026-11-30 | No published quota; reports of 403s and per-IP throttling | Undocumented Edge Read Aloud endpoint; no Microsoft text permitting third-party use found. Opt-in only, never default. |
| gTTS | Last release 2024-11-10 | Upstream can break without notice | Undocumented Google Translate function, not affiliated with Google |
| openai.fm, xAI console TTS | Used by `lenML/oai-tts-router` | IP-sensitive, rate-limited | Scraped web demos, unsanctioned |

### Prior art

| Project | Language / licence | Stars | Speech providers | Fallback | Playground | OAuth |
|---|---|---|---|---|---|---|
| LiteLLM | Python / MIT core | 64.9k | STT 10 (incl. Gnani), TTS 9 | Yes | Comparison UI UNVERIFIED | No |
| 9router | JS / MIT | 33.3k | ~10 STT, ~20 TTS | Yes | Per-provider test cards; no side-by-side seen | Yes (Codex STT) |
| OmniRoute (9router fork) | TS / MIT | 93.3k | Count UNVERIFIED | Yes | UNVERIFIED | Yes (Grok TTS and STT) |
| CLIProxyAPI | Go / MIT | 60.4k | 1 TTS (Grok), Codex realtime | Account rotation | No | Yes |
| Bifrost | Go / Apache-2.0 | 10.3k | Count UNVERIFIED | Yes | UNVERIFIED | No |
| Portkey gateway | TS / MIT | 13.5k | ~5 | Yes | No | No |
| LocalAI | Go / MIT | 50.8k | Local backends only | Model failover | Built-in web UI | No |
| Speaches | Python / MIT | 3.8k | Local: faster-whisper, Kokoro, Piper | No | UNVERIFIED | No |
| Kokoro-FastAPI | Python / Apache-2.0 | 5.8k | 1 | No | Web UI | No |
| Pipecat | Python / BSD-2 | 17.7k | ~60 services (framework, not a gateway) | In code | No | No |
| LiveKit Agents | Python / Apache-2.0 | 15.5k | ~100 plugins (framework) | UNVERIFIED | No | No |
| voicemux (dotCipher) | Rust / MIT | 3 | Deepgram, ElevenLabs, OpenAI, generic OpenAI-compatible | Yes (ordered chains) | No | No |
| oai-tts-router | TS / AGPL-3.0 | 6 | 5 free TTS routes | Yes | Not checked | No |

### Gap

- Routing behind one API is solved at scale (LiteLLM, 9router/OmniRoute, Bifrost). voicemux is
  already a Rust single-binary speech router with fallback chains, though tiny, with no auth or UI.
- Subscription speech is thin: only Codex OAuth STT (outside OpenAI's sanctioned flow) and Grok
  Build OAuth are real. Anthropic and Google enforce against token reuse. OAuth is not a credible
  headline feature.
- Open ground: a speech-first single binary with native adapters for the long tail the LLM
  gateways skip (Soniox, Speechmatics, Gladia, Sarvam, Gnani, Smallest, Krutrim, YourVoic, Rime),
  built-in local engines, and a side-by-side comparison playground (same audio or text across N
  providers with latency, cost and word error rate). No project found has that playground.

### Sources

github.com/decolua/9router (`docs/CODEX_STT.md`, provider registry), github.com/openai/codex,
github.com/router-for-me/CLIProxyAPI, github.com/cheaper-inference/OmniRoute,
developers.openai.com/siwc, code.claude.com/docs/en/legal-and-compliance, antigravity.google/terms,
docs.litellm.ai (audio_transcription, text_to_speech), github.com/rany2/edge-tts,
github.com/pndurette/gTTS, github.com/dotCipher/voicemux, github.com/lenML/oai-tts-router,
github.com/speaches-ai/speaches, github.com/remsky/Kokoro-FastAPI, github.com/mudler/LocalAI,
github.com/pipecat-ai/pipecat, github.com/livekit/agents, github.com/Portkey-AI/gateway,
github.com/maximhq/bifrost

## 2. Big clouds and LLM/inference platforms

"/hr" figures are derived from per-minute list prices. "?" means not stated on the pages read.

### STT (non-streaming REST)

| Provider | Model IDs | Free tier | Paid | Auth / base URL | OpenAI-compatible | hi / gu |
|---|---|---|---|---|---|---|
| OpenAI | `gpt-transcribe` (current); `whisper-1`, `gpt-4o-transcribe`, `gpt-4o-mini-transcribe`, `gpt-4o-transcribe-diarize` (shut down 2027-02-26) | None stated | gpt-transcribe $0.27/hr; whisper-1 $0.36/hr; 4o-mini $0.18/hr | Bearer; `api.openai.com/v1` | Native | yes / not in list |
| Gemini API | `gemini-3.5-transcribe`; any audio-in model | Free-of-charge tier per model; limits shown only in AI Studio; free data used for training | ~$0.30/hr | `x-goog-api-key`; `generativelanguage.googleapis.com/v1beta/interactions` | No audio routes | ? / ? |
| Google Cloud STT | `chirp_3`, `chirp_2`, `long`, `short` | V1: 60 min/month; V2: none | $0.96/hr; dynamic batch $0.18/hr | Service-account OAuth; regional hosts | No | yes / yes |
| Azure Speech | real-time, fast, batch | F0: 5 h/month real-time | $1.00/hr real-time, $0.36 fast, $0.18 batch | UNVERIFIED | No | yes / yes |
| AWS Transcribe | | 60 min/month for 12 months | $0.006/min batch (page example; confirm) | SigV4; batch is S3-based | No | yes / yes |
| IBM Watson STT | `hi-IN_Telephony` etc. | Lite: 500 min/month | $1.20/hr | UNVERIFIED | No | yes (telephony) / no |
| Groq | `whisper-large-v3`, `whisper-large-v3-turbo` | Free plan exists; limits UNVERIFIED; 25 MB file cap | $0.111/hr; turbo $0.04/hr | Bearer; `api.groq.com/openai/v1` | Yes | ? / ? |
| Together | `openai/whisper-large-v3`, `nvidia/parakeet-tdt-0.6b-v3` | None stated | $0.09/hr | Bearer; `api.together.ai/v1` | Yes | ? / ? |
| Fireworks | Possibly withdrawn; UNVERIFIED | | | | | |
| DeepInfra | Whisper v3 and turbo, Qwen3-ASR, Voxtral | None stated | turbo $0.012/hr; v3 $0.027/hr | API key; `api.deepinfra.com/v1/openai` (audio paths UNVERIFIED) | UNVERIFIED | ? / ? |
| Cloudflare Workers AI | `@cf/openai/whisper-large-v3-turbo`, `@cf/deepgram/nova-3` | 10,000 neurons/day recurring (~214 min/day of turbo, derived) | whisper $0.03/hr; nova-3 $0.31/hr | Bearer; `api.cloudflare.com/client/v4/accounts/{id}/ai/run/{model}` | No | ? / ? |
| HF Inference Providers | e.g. `openai/whisper-large-v3:together` | Free users get no credits | Pass-through | Bearer `hf_`; `router.huggingface.co/v1` | Yes | model-dependent |
| Mistral | `voxtral-mini-transcribe-3-0`, `voxtral-small-transcribe-3-0` | None (free mode returns HTTP 402) | $0.21/hr; small $0.24/hr | Bearer; `api.mistral.ai/v1/audio/transcriptions` | Path matches | yes / no |
| xAI | `grok-voice-transcribe-2.0` | None stated | $0.10/hr | Bearer; `api.x.ai/v1/stt` | No | yes / not listed |
| MiniMax | `asr-1.0` | None stated | $0.38/hr | Bearer; `api.minimax.io/v1/speech_to_text` | No | not listed |
| OpenRouter | `openai/whisper-large-v3`, `microsoft/mai-transcribe-2`, others | None seen | Per model | Bearer; `openrouter.ai/api/v1` | Yes | model-dependent |
| NVIDIA build | Parakeet, `nvidia/nemotron-transcribe`, Whisper v3 | UNVERIFIED | UNVERIFIED | UNVERIFIED | UNVERIFIED | yes / no |
| Replicate, fal.ai | Whisper variants | None | Per-second or unclear | UNVERIFIED | No | model-dependent |
| SambaNova, Cerebras | No audio models | | | | | |

### TTS (non-streaming REST)

| Provider | Model IDs | Free tier | Paid per 1M chars | Auth / endpoint | OpenAI-compatible | hi / gu |
|---|---|---|---|---|---|---|
| OpenAI | `tts-1`, `tts-1-hd`, `gpt-4o-mini-tts` (all shut down 2027-01-06) | None stated | $15; $30; ~$15 | Bearer; `/v1/audio/speech` | Native | yes / not in list |
| Gemini API | `gemini-3.8-flash-tts`, `gemini-3.8-flash-lite-tts` | Free-of-charge tier; limits not published | Audio out $9/1M tokens flash, $6 lite; doubles 2027-01-01 | `x-goog-api-key`; `/v1beta/interactions`; WAV 24 kHz | No | yes / yes |
| Google Cloud TTS | Chirp 3 HD, Neural2, WaveNet, Standard | Monthly: 4M chars Standard/WaveNet, 1M Neural2/Chirp 3 HD (from indexed copies) | $4; $16; $30 Chirp 3 HD | Service-account OAuth | No | yes / yes |
| Azure Speech | `hi-IN-SwaraNeural`, `gu-IN-DhwaniNeural`, others | F0: 0.5M chars/month | $15 neural; $22 HD | UNVERIFIED | No | yes / yes |
| AWS Polly | standard, neural, long-form, generative | 5M standard/month; 1M neural for 12 months | $4; $16; $100; $30 | SigV4 | No | yes / no |
| IBM Watson TTS | | Lite: 10,000 chars/month | from $20 | UNVERIFIED | No | UNVERIFIED |
| Groq | `canopylabs/orpheus-v1-english` (preview) | Limits UNVERIFIED | $22 | Bearer; `/openai/v1/audio/speech` | Yes | no / no |
| Together | `hexgrad/Kokoro-82M`, Qwen3-TTS, Cartesia Sonic-3 | None stated | $4; $20; $65 | Bearer; `/v1/audio/speech` | Yes | ? / ? |
| DeepInfra | Kokoro, Chatterbox multilingual, MiMo-V2.5-tts, Orpheus | MiMo listed at $0.00 | $0.99; $1.00; $0; $7 | API key; paths UNVERIFIED | UNVERIFIED | ? / ? |
| Cloudflare | `@cf/myshell-ai/melotts`, `@cf/deepgram/aura-2-en` | Same 10k neurons/day | melotts $0.0002/audio min; aura-2 $30 | As STT | No | ? |
| HF Inference Providers | e.g. `hexgrad/Kokoro-82M` | As STT | Pass-through | `router.huggingface.co/v1/audio/speech` | Yes | model-dependent |
| Mistral | `voxtral-mini-tts-3-0` (preview) | None | $13 | Bearer; path inferred | Likely | ? / ? |
| xAI | default voice `eve` | None stated | $15 | Bearer; `api.x.ai/v1/tts`; 60,000 chars max | No | yes / no |
| MiniMax | `speech-2.8-hd`, `speech-2.8-turbo` | None stated | $100; $60 | Bearer; `api.minimax.io/v1/t2a_v2` | No | yes / no |
| OpenRouter | ElevenLabs v3, Gemini TTS, Voxtral TTS, one `:free` model | One free model | Per model | Bearer; `/api/v1/audio/speech` | Yes | model-dependent |
| NVIDIA build, Replicate, fal.ai | Magpie, Chatterbox, Kokoro, MiniMax | None or UNVERIFIED | $20-100 on fal | UNVERIFIED | No | ? / ? |

### Notes

- Best genuinely free: Cloudflare Workers AI (10,000 neurons/day recurring, about 3.5 h of Whisper
  turbo daily; not OpenAI-shaped). Gemini API free tier is the only free option confirmed for both
  Hindi and Gujarati TTS (limits unpublished, free data used for training). Azure F0 and Google
  Cloud TTS have recurring free quotas covering both languages but need a cloud account. Groq has
  a free plan; limits not confirmed.
- OpenAI is retiring its speech lineup: the three TTS models shut down 2027-01-06 with no
  `/v1/audio/speech` successor named (migration target is Realtime-only), and four of five
  transcription models shut down 2027-02-26, leaving `gpt-transcribe`. The OpenAI wire format
  remains the de facto standard (Groq, Together, OpenRouter, HF, Mistral use it).
- Gemini moved to a new Interactions endpoint; its 3.8 TTS prices double on 2027-01-01.
- Mistral has no free API; Hugging Face free users get no credits.
- OpenRouter routes both audio endpoints, OpenAI-compatible: one adapter reaches many models.
- xAI STT at $0.10/hr is the cheapest first-party rate found, on its own `/v1/stt` shape.
- Gujarati on clouds: STT and TTS on Google Cloud and Azure; STT only on AWS; TTS only on Gemini.
- Auth shapes the gateway must support beyond a bearer key: custom header names, Basic, HMAC
  signing (iFlytek), AWS SigV4, Google service-account OAuth, Krutrim JWT, Bhashini two-step.

### Sources

developers.openai.com/api/docs (pricing, speech-to-text, text-to-speech), aistudio.google.com/docs,
cloud.google.com/speech-to-text/pricing, cloud.google.com/text-to-speech/pricing,
azure.microsoft.com pricing and prices.azure.com retail API, aws.amazon.com/transcribe/pricing,
aws.amazon.com/polly/pricing, ibm.com/products/speech-to-text/pricing, console.groq.com/docs,
together.ai/pricing, fireworks.ai/pricing, deepinfra.com/models,
developers.cloudflare.com/workers-ai/platform/pricing, huggingface.co/docs/inference-providers,
docs.mistral.ai, docs.grok.com, platform.minimax.io/docs, openrouter.ai/docs,
build.nvidia.com/explore/speech, replicate.com/pricing, fal.ai/pricing
