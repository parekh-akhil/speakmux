"""The checks of the gateway in front of Sarvam, started with sarvam.toml.

Run them with `python scripts/e2e/openai_sdk.py --provider sarvam`. Each check
is one request to the gateway; README.md says how many reach Sarvam.
"""

import json

SAARAS = "sarvam/saaras:v4"
OLDER_SAARAS = "sarvam/saaras:v3"
BULBUL = "sarvam/bulbul:v4-flash"
OLDER_BULBUL = "sarvam/bulbul:v3"
VOICE = "shubh_enhi_ads"
SENTENCE = "This is a test of the narrator."
HINDI = "\u092f\u0939 \u090f\u0915 \u092a\u0930\u0940\u0915\u094d\u0937\u0923 \u0939\u0948\u0964"
PROMPT = "Priya Deshmukh, Ahmedabad"


def checks(sdk):
    """The checks, as (name, check) pairs; `sdk` is openai_sdk.py, with its helpers."""
    require, transcribe, speak = sdk.require, sdk.transcribe, sdk.speak

    def lists(client):
        ids = {model.id for model in client.models.list()}
        wanted = {"listen", "speak", SAARAS, OLDER_SAARAS, BULBUL, OLDER_BULBUL}
        require(wanted <= ids, "a model is missing")
        counts = []
        for model, voice, count in [(BULBUL, VOICE, 222), (OLDER_BULBUL, "shubh", 37)]:
            params = {"params": {"model": model}}
            answer = client.get("/audio/voices", cast_to=object, options=params)
            voices = [voice["id"] for voice in answer["data"]]
            require(len(voices) == count and voice in voices, f"the {count} voices are not listed")
            counts.append(str(count))
        return f"{len(ids)} models, {' and '.join(counts)} voices"

    def hinted(model, clip, language, letters, first, last):
        def check(client):
            raw = transcribe(client, model, clip, language=language)
            text = raw.parse().text
            require(sdk.answered_by(raw, model), "another model answered")
            require(sdk.has_letters(text, first, last), f"the transcript is not in {letters}")
            return text.strip()

        return check

    def found(client):
        text = transcribe(client, SAARAS, "hi-weather.wav").parse().text
        require(sdk.has_letters(text, "\u0900", "\u097f"), "the transcript is not in Devanagari")
        return text.strip()

    def prompt(client):
        text = transcribe(client, SAARAS, "en-names.wav", language="en", prompt=PROMPT).parse().text
        require("friday" in text.lower(), "the transcript is not of this clip")
        return text.strip()

    def verbose(client, model, *granularities):
        return transcribe(
            client,
            model,
            "en-weather.wav",
            language="en",
            response_format="verbose_json",
            timestamp_granularities=list(granularities),
        )

    def timed(granularity):
        def check(client):
            times = json.loads(verbose(client, SAARAS, granularity).content)[f"{granularity}s"]
            require(times and times[-1]["end"] > 2, f"no {granularity} timings")
            return f"{len(times)} {granularity}s, the last ends at {times[-1]['end']} s"

        return check

    def fallback(client):
        raw = transcribe(client, "listen", "en-weather.wav", language="en")
        require("mumbai" in raw.parse().text.lower(), "the transcript does not name the city")
        attempts = raw.headers["x-speakmux-attempts"]
        require("sarvam-rejected/saaras:v4 provider_auth" in attempts, "no rejected attempt")
        require(raw.headers["x-speakmux-provider"] == "sarvam", "the second target did not answer")
        return attempts

    def speech(model, voice, text, response_format, starts, **options):
        def check(client):
            raw = speak(client, model, voice, text, response_format=response_format, **options)
            audio = raw.content
            require(audio.startswith(starts), f"the answer does not start as {response_format}")
            require(raw.headers.get("x-speakmux-ignored") is None, "a field was ignored")
            if response_format == "wav":
                channels, rate, bits, seconds = sdk.wav(audio)
                require(seconds > 0.5, "the audio is too short")
                return f"{seconds:.1f} s, {rate} Hz, {bits} bit, {channels} channel"
            return f"{len(audio)} bytes, {raw.headers['content-type']}"

        return check

    def pcm(client):
        audio = speak(client, BULBUL, VOICE, SENTENCE, response_format="pcm").content
        require(len(audio) > 24000 and len(audio) % 2 == 0, "not 16-bit PCM of any length")
        require(not audio.startswith(b"RIFF"), "the PCM has a WAV header")
        return f"{len(audio) / 48000:.1f} s at 24000 Hz"

    def alias(client):
        raw = speak(client, "speak", "narrator", SENTENCE)
        _, _, _, seconds = sdk.wav(raw.content)
        require(sdk.answered_by(raw, OLDER_BULBUL), "another model answered")
        return f"{raw.headers['x-speakmux-attempts']}, {seconds:.1f} s"

    def both(client):
        verbose(client, SAARAS, "word", "segment")

    def older_words(client):
        verbose(client, OLDER_SAARAS, "word")

    def unknown_voice(client):
        speak(client, BULBUL, "troy", SENTENCE)

    def too_fast(client):
        speak(client, BULBUL, VOICE, SENTENCE, speed=2.5)

    refused = sdk.refused
    bad_request = sdk.openai.BadRequestError
    english = ("en-weather.wav", "en", "Latin letters", "a", "z")
    hindi = ("hi-weather.wav", "hi", "Devanagari", "\u0900", "\u097f")
    gujarati = ("gu-weather.wav", "gu", "Gujarati", "\u0a80", "\u0aff")
    return [
        ("model and voice lists", lists),
        ("English with a hint", hinted(SAARAS, *english)),
        ("Hindi with a hint", hinted(SAARAS, *hindi)),
        ("Gujarati with a hint", hinted(SAARAS, *gujarati)),
        ("Hindi with saaras:v3", hinted(OLDER_SAARAS, *hindi)),
        ("Hindi found", found),
        ("prompt as key terms", prompt),
        ("word timings", timed("word")),
        ("segment timings", timed("segment")),
        ("fallback after a rejected key", fallback),
        ("speech, WAV", speech(BULBUL, VOICE, SENTENCE, "wav", b"RIFF")),
        ("speech, PCM", pcm),
        ("speech, MP3", speech(BULBUL, VOICE, SENTENCE, "mp3", (b"ID3", b"\xff"))),
        ("speech, Opus", speech(BULBUL, VOICE, SENTENCE, "opus", b"OggS")),
        ("speech, FLAC", speech(BULBUL, VOICE, SENTENCE, "flac", b"fLaC")),
        ("speed 1.5", speech(BULBUL, VOICE, SENTENCE, "wav", b"RIFF", speed=1.5)),
        ("Hindi speech", speech(BULBUL, VOICE, HINDI, "wav", b"RIFF")),
        ("alias narrator, bulbul:v3", alias),
        ("words and segments together", refused(bad_request, "unsupported_capability", both)),
        ("saaras:v3 with words", refused(bad_request, "unsupported_capability", older_words)),
        ("voice not in the list", refused(bad_request, "unsupported_capability", unknown_voice)),
        ("speed out of range", refused(bad_request, "unsupported_capability", too_fast)),
    ]
