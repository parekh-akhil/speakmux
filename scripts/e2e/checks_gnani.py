"""The checks of the gateway in front of Gnani, started with gnani.toml.

Run them with `python scripts/e2e/openai_sdk.py --provider gnani --pause 1.2`:
Gnani allows one request a second. Each check is one request to the gateway;
README.md says how many reach Gnani.
"""

PRISMA = "gnani/prisma-v3.0"
OLDER_PRISMA = "gnani/prisma-v2.5"
TIMBRE = "gnani/timbre-v3.0"
OLDER_TIMBRE = "gnani/timbre-v2.5"
SENTENCE = "This is a test of the narrator."
HINDI = "\u092f\u0939 \u090f\u0915 \u092a\u0930\u0940\u0915\u094d\u0937\u0923 \u0939\u0948\u0964"
PROMPT = "Priya Deshmukh, Ahmedabad"


def checks(sdk):
    """The checks, as (name, check) pairs; `sdk` is openai_sdk.py, with its helpers."""
    require, transcribe, speak = sdk.require, sdk.transcribe, sdk.speak

    def lists(client):
        ids = {model.id for model in client.models.list()}
        wanted = {"listen", "speak", PRISMA, OLDER_PRISMA, TIMBRE, OLDER_TIMBRE}
        require(wanted <= ids, "a model is missing")
        answer = client.get("/audio/voices", cast_to=object, options={"params": {"model": TIMBRE}})
        voices = [voice["id"] for voice in answer["data"]]
        require(len(voices) == 34 and "Avinash" in voices, "the 34 voices are not listed")
        return f"{len(ids)} models, {len(voices)} voices"

    def hinted(model, clip, language, letters, first, last):
        def check(client):
            raw = transcribe(client, model, clip, language=language)
            text = raw.parse().text
            require(sdk.answered_by(raw, model), "another model answered")
            require(sdk.has_letters(text, first, last), f"the transcript is not in {letters}")
            return text.strip()

        return check

    def found(client):
        text = transcribe(client, PRISMA, "hi-weather.wav").parse().text
        require(sdk.has_letters(text, "\u0900", "\u097f"), "the transcript is not in Devanagari")
        return text.strip()

    def prompt(client):
        text = transcribe(client, PRISMA, "en-names.wav", language="en", prompt=PROMPT).parse().text
        require("friday" in text.lower(), "the transcript is not of this clip")
        return text.strip()

    def fallback(client):
        raw = transcribe(client, "listen", "en-weather.wav", language="en")
        require("mumbai" in raw.parse().text.lower(), "the transcript does not name the city")
        attempts = raw.headers["x-speakmux-attempts"]
        require("gnani-rejected/prisma-v3.0 provider_auth" in attempts, "no rejected attempt")
        require(raw.headers["x-speakmux-provider"] == "gnani", "the second target did not answer")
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
        audio = speak(client, TIMBRE, "Avinash", SENTENCE, response_format="pcm").content
        require(len(audio) > 24000 and len(audio) % 2 == 0, "not 16-bit PCM of any length")
        require(not audio.startswith(b"RIFF"), "the PCM has a WAV header")
        return f"{len(audio) / 48000:.1f} s at 24000 Hz"

    def alias(client):
        raw = speak(client, "speak", "narrator", SENTENCE)
        _, _, _, seconds = sdk.wav(raw.content)
        require(sdk.answered_by(raw, TIMBRE), "another model answered")
        return f"{raw.headers['x-speakmux-attempts']}, {seconds:.1f} s"

    def segments(client):
        transcribe(client, PRISMA, "en-weather.wav", language="en", response_format="verbose_json")

    def older_without_language(client):
        transcribe(client, OLDER_PRISMA, "en-weather.wav")

    def unknown_voice(client):
        speak(client, TIMBRE, "troy", SENTENCE)

    def too_fast(client):
        speak(client, TIMBRE, "Avinash", SENTENCE, speed=1.5)

    refused = sdk.refused
    bad_request = sdk.openai.BadRequestError
    english = ("en-weather.wav", "en", "Latin letters", "a", "z")
    hindi = ("hi-weather.wav", "hi", "Devanagari", "\u0900", "\u097f")
    gujarati = ("gu-weather.wav", "gu", "Gujarati", "\u0a80", "\u0aff")
    return [
        ("model and voice lists", lists),
        ("English with a hint", hinted(PRISMA, *english)),
        ("Hindi with a hint", hinted(PRISMA, *hindi)),
        ("Gujarati with a hint", hinted(PRISMA, *gujarati)),
        ("Hindi with prisma-v2.5", hinted(OLDER_PRISMA, *hindi)),
        ("Hindi found", found),
        ("prompt as key terms", prompt),
        ("fallback after a rejected key", fallback),
        ("speech, WAV", speech(TIMBRE, "Avinash", SENTENCE, "wav", b"RIFF")),
        ("speech, PCM", pcm),
        ("speech, MP3", speech(TIMBRE, "Avinash", SENTENCE, "mp3", (b"ID3", b"\xff"))),
        ("speech, Opus", speech(TIMBRE, "Avinash", SENTENCE, "opus", b"OggS")),
        ("speed 1.2", speech(TIMBRE, "Avinash", SENTENCE, "wav", b"RIFF", speed=1.2)),
        ("Hindi speech", speech(TIMBRE, "Avinash", HINDI, "wav", b"RIFF")),
        ("timbre-v2.5", speech(OLDER_TIMBRE, "Falak", SENTENCE, "wav", b"RIFF")),
        ("alias narrator", alias),
        ("segments", refused(bad_request, "unsupported_capability", segments)),
        (
            "prisma-v2.5 with no language",
            refused(bad_request, "unsupported_capability", older_without_language),
        ),
        ("voice not in the table", refused(bad_request, "unsupported_capability", unknown_voice)),
        ("speed out of range", refused(bad_request, "unsupported_capability", too_fast)),
    ]
