"""The checks of the gateway in front of OpenAI, started with openai.toml.

Run them with `python scripts/e2e/openai_sdk.py --provider openai`. Each check
is one request to the gateway; README.md says how many reach OpenAI.
"""

import time

TRANSCRIBE = "openai/gpt-transcribe"
LIVE = "openai/gpt-live-transcribe"
PROMPT = "Priya Deshmukh, Ahmedabad"


def checks(sdk):
    """The checks, as (name, check) pairs; `sdk` is openai_sdk.py, with its helpers."""
    require, transcribe = sdk.require, sdk.transcribe

    def lists(client):
        ids = {model.id for model in client.models.list()}
        require({"listen", TRANSCRIBE, LIVE} <= ids, "a model is missing")
        others = {model for model in ids if model.startswith("openai/")} - {TRANSCRIBE, LIVE}
        require(not others, "a model that is not for transcription is listed")
        return f"{len(ids)} models"

    def hinted(clip, language, letters, first, last):
        def check(client):
            raw = transcribe(client, TRANSCRIBE, clip, language=language)
            text = raw.parse().text
            require(sdk.answered_by(raw, TRANSCRIBE), "another model answered")
            require(sdk.has_letters(text, first, last), f"the transcript is not in {letters}")
            return text.strip()

        return check

    def found(client):
        text = transcribe(client, TRANSCRIBE, "hi-weather.wav").parse().text
        require(sdk.has_letters(text, "\u0900", "\u097f"), "the transcript is not in Devanagari")
        return text.strip()

    def prompt(client):
        clip = "en-names.wav"
        text = transcribe(client, TRANSCRIBE, clip, language="en", prompt=PROMPT).parse().text
        require("friday" in text.lower(), "the transcript is not of this clip")
        return text.strip()

    def fallback(client):
        raw = transcribe(client, "listen", "en-weather.wav", language="en")
        require("mumbai" in raw.parse().text.lower(), "the transcript does not name the city")
        attempts = raw.headers["x-speakmux-attempts"]
        require("openai-rejected/gpt-transcribe provider_auth" in attempts, "no rejected attempt")
        require(raw.headers["x-speakmux-provider"] == "openai", "the second target did not answer")
        return attempts

    def segments(client):
        transcribe(client, TRANSCRIBE, "en-weather.wav", response_format="verbose_json")

    def words(client):
        transcribe(
            client,
            TRANSCRIBE,
            "en-weather.wav",
            response_format="verbose_json",
            timestamp_granularities=["word"],
        )

    refused = sdk.refused
    bad_request = sdk.openai.BadRequestError
    english = ("en-weather.wav", "en", "Latin letters", "a", "z")
    hindi = ("hi-weather.wav", "hi", "Devanagari", "\u0900", "\u097f")
    return [
        ("model list", lists),
        ("English with a hint", hinted(*english)),
        ("Hindi with a hint", hinted(*hindi)),
        ("Hindi found", found),
        ("prompt", prompt),
        ("fallback after a rejected key", fallback),
        ("segments", refused(bad_request, "unsupported_capability", segments)),
        ("word timings", refused(bad_request, "unsupported_capability", words)),
    ]


def streamed(sdk):
    """The checks of a clip's text as events, `--stream` for this provider."""
    require = sdk.require

    def events(clip, language, first_letter, last_letter):
        def check(client):
            began = time.monotonic()
            first, text, done = None, "", None
            with open(sdk.AUDIO / clip, "rb") as audio:
                answer = client.audio.transcriptions.create(
                    model=TRANSCRIBE, file=audio, language=language, stream=True
                )
                for event in answer:
                    require(done is None, "an event came after transcript.text.done")
                    if event.type == "transcript.text.delta":
                        first = first or time.monotonic() - began
                        text += event.delta
                    elif event.type == "transcript.text.done":
                        done = event.text
            require(done, "the transcript has no end")
            require(text.strip() == done.strip(), "the pieces are not the whole text")
            require(sdk.has_letters(done, first_letter, last_letter), "other letters came")
            last = time.monotonic() - began
            return f"first words after {first:.2f} s, all after {last:.2f} s"

        return check

    return [
        ("English as events", events("en-weather.wav", "en", "a", "z")),
        ("longer English as events", events("en-long.wav", "en", "a", "z")),
        ("Hindi as events", events("hi-weather.wav", "hi", "\u0900", "\u097f")),
    ]
