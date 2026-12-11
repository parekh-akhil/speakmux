# Test audio

Short speech clips used by provider tests, live and recorded. All clips are 16 kHz, mono, 16-bit
PCM WAV, recorded by the project maintainer in their own voice and released under the repository's
Apache-2.0 licence. Levels are as recorded.

The text below is what was spoken. Tests compare a provider's transcript against it loosely
(case, punctuation and script may differ between providers).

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

## Adding a clip

Record your own voice, or use audio you hold the rights to release under Apache-2.0. Do not add
synthetic speech from a vendor's engine, and say nothing personal in a clip. Convert to 16 kHz mono
16-bit WAV, keep it under 15 seconds, and add a row to the table with the exact spoken text.
