"""The checks of the gateway in front of the Gemini API, started with gemini.toml.

Run them with `python scripts/e2e/openai_sdk.py --provider gemini`. Each
check is one request to the gateway; README.md says how many reach Google.
"""

import json

TRANSCRIBE = "gemini/gemini-3.5-transcribe"
FLASH = "gemini/gemini-3.8-flash-tts"
LITE = "gemini/gemini-3.8-flash-lite-tts"
PROMPT = "Priya Deshmukh, Ahmedabad"
ENGLISH = "This is a test of the narrator."
HINDI = "\u092f\u0939 \u090f\u0915 \u092a\u0930\u0940\u0915\u094d\u0937\u0923 \u0939\u0948\u0964"
GUJARATI = "\u0a86 \u0a8f\u0a95 \u0a95\u0ab8\u0acb\u0a9f\u0ac0 \u0a9b\u0ac7."
DEVANAGARI = ("\u0900", "\u097f")
GUJARATI_LETTERS = ("\u0a80", "\u0aff")


def checks(sdk):
    """The checks, as (name, check) pairs; `sdk` is openai_sdk.py, with its helpers."""
    require, transcribe, speak = sdk.require, sdk.transcribe, sdk.speak

    def lists(client):
        ids = {model.id for model in client.models.list()}
        require({"listen", "speak", TRANSCRIBE, FLASH, LITE} <= ids, "a model is missing")
        answer = client.get("/audio/voices", cast_to=object, options={"params": {"model": FLASH}})
        voices = {voice["id"] for voice in answer["data"]}
        require("Kore" in voices and "Puck" in voices, "a voice is missing")
        return f"{len(ids)} models, {len(voices)} voices"

    def hinted(clip, language, letters):
        def check(client):
            raw = transcribe(client, TRANSCRIBE, clip, language=language)
            text = raw.parse().text
            require(sdk.answered_by(raw, TRANSCRIBE), "another model answered")
            if letters:
                require(sdk.has_letters(text, *letters), "the transcript is in another script")
            else:
                require("mumbai" in text.lower(), "the transcript does not name the city")
            return text.strip()

        return check

    def prompt(client):
        text = transcribe(client, TRANSCRIBE, "en-names.wav", prompt=PROMPT).parse().text
        require("friday" in text.lower(), "the transcript is not of this clip")
        return text.strip()

    def words(client):
        raw = transcribe(
            client,
            TRANSCRIBE,
            "en-long.wav",
            response_format="verbose_json",
            timestamp_granularities=["word"],
        )
        answer = json.loads(raw.content)
        require(answer["words"] and answer["words"][-1]["end"] > 5, "no word timings")
        return f"{len(answer['words'])} words, the last ending at {answer['words'][-1]['end']} s"

    def fallback(client):
        raw = transcribe(client, "listen", "en-weather.wav", language="en")
        require("mumbai" in raw.parse().text.lower(), "the transcript does not name the city")
        attempts = raw.headers["x-speakmux-attempts"]
        rejected = "gemini-rejected/gemini-3.5-transcribe provider_auth"
        require(rejected in attempts, "no rejected attempt")
        return attempts

    def voiced(voice, text, model, language):
        """Speech from the chain `speak`: only `voice` and `input` are chosen."""

        def check(client):
            raw = speak(client, "speak", voice, text)
            _, rate, _, seconds = sdk.wav(raw.content)
            require(sdk.answered_by(raw, model), "another model answered")
            require(raw.headers["x-speakmux-language"] == language, "another language was used")
            require(seconds > 0.5, "the audio is too short")
            return f"{raw.headers['x-speakmux-attempts']}, {seconds:.1f} s, {rate} Hz"

        return check

    def pcm(client):
        audio = speak(client, FLASH, "Kore", ENGLISH, response_format="pcm").content
        require(len(audio) > 24000 and len(audio) % 2 == 0, "not 16-bit PCM of any length")
        require(not audio.startswith(b"RIFF"), "the PCM has a WAV header")
        return f"{len(audio) / 48000:.1f} s at 24000 Hz"

    def instructions(client):
        raw = speak(client, FLASH, "Kore", ENGLISH, instructions="Say it warmly and slowly.")
        _, _, _, seconds = sdk.wav(raw.content)
        require(raw.headers.get("x-speakmux-ignored") is None, "the instructions were ignored")
        return f"accepted, {seconds:.1f} s"

    def segments(client):
        transcribe(client, TRANSCRIBE, "en-long.wav", response_format="verbose_json")

    def prompt_and_words(client):
        transcribe(
            client,
            TRANSCRIBE,
            "en-long.wav",
            prompt=PROMPT,
            response_format="verbose_json",
            timestamp_granularities=["word"],
        )

    def faster(client):
        speak(client, FLASH, "Kore", ENGLISH, speed=1.25)

    def mp3(client):
        speak(client, FLASH, "Kore", ENGLISH, response_format="mp3")

    refused, bad_request = sdk.refused, sdk.openai.BadRequestError
    return [
        ("model and voice lists", lists),
        ("English with a hint", hinted("en-weather.wav", "en", None)),
        ("Hindi with a hint", hinted("hi-weather.wav", "hi", DEVANAGARI)),
        ("Gujarati with a hint", hinted("gu-weather.wav", "gu", GUJARATI_LETTERS)),
        ("prompt as custom vocabulary", prompt),
        ("word timings", words),
        ("fallback after a rejected key", fallback),
        ("alias narrator, English", voiced("narrator", ENGLISH, FLASH, "en")),
        ("alias narrator, Hindi", voiced("narrator", HINDI, FLASH, "hi")),
        # The SDK requires `voice`; `openai.omit` leaves it out of the body.
        ("no voice, Gujarati", voiced(sdk.openai.omit, GUJARATI, LITE, "gu")),
        ("speech, PCM", pcm),
        ("instructions", instructions),
        ("segments", refused(bad_request, "unsupported_capability", segments)),
        ("prompt with word timings", refused(bad_request, "unsupported_capability", prompt_and_words)),
        ("speed", refused(bad_request, "unsupported_capability", faster)),
        ("MP3", refused(bad_request, "unsupported_format", mp3)),
    ]
