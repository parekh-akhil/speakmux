# Test audio

Short speech clips for provider tests, live and recorded. All clips are 16 kHz, mono, 16-bit
PCM WAV, recorded by the project maintainer in their own voice and released under the repository's
Apache-2.0 licence. Levels are as recorded.

The text below is what was spoken. It is the reference for people who read a transcript, and for
accuracy checks that are not written yet. No test compares a transcript with it today: the
conformance checks only require that a transcript is not empty. A provider's transcript may differ
from the spoken text in case, punctuation, script and single words.

The last column says what each clip is meant for. Not every clip is used by a test yet; see
[Which clips the tests use](#which-clips-the-tests-use).

| File              | Language            | Spoken text                                                                                                                                              | Used for                       |
| ----------------- | ------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------ |
| `en-weather.wav`  | English             | What is the weather in Mumbai today?                                                                                                                     | Basic short clip               |
| `en-numbers.wav`  | English             | Set a timer for twenty five minutes and remind me at seven thirty.                                                                                       | Numbers and times              |
| `en-names.wav`    | English             | Send the report to Priya Deshmukh in Ahmedabad before Friday.                                                                                            | Names and places, prompt       |
| `en-long.wav`     | English             | Speech recognition turns spoken words into text. A good system handles accents, background noise, and people who change language in the middle of a sentence. | Segments and word timings      |
| `hi-weather.wav`  | Hindi               | आज मुंबई में मौसम कैसा है?                                                                                                                                  | Basic Hindi                    |
| `hi-numbers.wav`  | Hindi               | कल सुबह साढ़े छह बजे का अलार्म लगा दो।                                                                                                                       | Hindi numbers and times        |
| `hi-mixed.wav`    | Hindi and English   | ठीक है, मैं आपका workout playlist चला रहा हूँ।                                                                                                               | Mixed Hindi and English        |
| `gu-weather.wav`  | Gujarati            | આજે સુરતમાં હવામાન કેવું છે?                                                                                                                                | Basic Gujarati                 |
| `gu-reminder.wav` | Gujarati and English | કાલે સવારે દસ વાગે મને remind કરાવજો કે મારે call કરવાનો છે.                                                                                                 | Gujarati times, mixed language |
| `gu-mixed.wav`    | Gujarati and English | સારું, હું તમારું workout playlist વગાડું છું.                                                                                                                | Mixed Gujarati and English     |

## Which clips the tests use

The Groq tests send clips, in `crates/speakmux-providers/src/groq/tests.rs`. The live tests send the
same clips as the recorded tests. The routing test in
`crates/speakmux-providers/tests/routing_groq.rs` sends `en-weather.wav` through a chain.

The tests of Deepgram and Gemini, in `crates/speakmux-providers/src/deepgram/tests.rs` and
`crates/speakmux-providers/src/gemini/tests.rs`, send the clips below and `gu-weather.wav` too, live
and recorded. The live tests of Gnani, in `crates/speakmux-providers/src/gnani/live.rs`, send the
weather clips and `en-names.wav`, and `en-long.wav` three times over as a clip that is too long; no
recorded test of Gnani sends a clip until its recordings are committed. The live script of the
gateway, `scripts/e2e/openai_sdk.py`, sends clips of this table through the gateway to each provider
it has a run for.

| File             | Used by the checks for                                             |
| ---------------- | ------------------------------------------------------------------ |
| `en-weather.wav` | Plain transcription, the English language hint, the error answers  |
| `hi-weather.wav` | The Hindi language hint                                            |
| `gu-weather.wav` | The Gujarati language hint (Deepgram, Gemini and Gnani)            |
| `en-names.wav`   | The prompt                                                         |
| `en-long.wav`    | Segment timings and word timings                                   |

`scripts/e2e/live.py` sends the weather clips and `en-numbers.wav` to a live transcription.

No test uses `hi-numbers.wav`, `hi-mixed.wav`, `gu-reminder.wav` or
`gu-mixed.wav` yet.

## Adding a clip

Record your own voice, or use audio you hold the rights to release under Apache-2.0. Do not add
synthetic speech from a vendor's engine, and say nothing personal in a clip. Convert to 16 kHz mono
16-bit WAV, keep it under 15 seconds, and add a row to the table with the exact spoken text.
