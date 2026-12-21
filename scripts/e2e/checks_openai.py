"""The checks of the gateway in front of OpenAI, started with openai.toml.

Run them with `python scripts/e2e/openai_sdk.py --provider openai`. Each check
is one request to the gateway; README.md says how many reach OpenAI.
"""

TRANSCRIBE = "openai/gpt-transcribe"
PROMPT = "Priya Deshmukh, Ahmedabad"


def checks(sdk):
    """The checks, as (name, check) pairs; `sdk` is openai_sdk.py, with its helpers."""
    require, transcribe = sdk.require, sdk.transcribe

    def lists(client):
        ids = {model.id for model in client.models.list()}
        require({"listen", TRANSCRIBE} <= ids, "a model is missing")
        speech = [model for model in ids if model.startswith("openai/") and model != TRANSCRIBE]
        require(not speech, "a model other than gpt-transcribe is listed")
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
