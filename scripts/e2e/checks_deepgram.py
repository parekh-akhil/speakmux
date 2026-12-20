"""The checks of the gateway in front of Deepgram, started with deepgram.toml.

Run them with `python scripts/e2e/openai_sdk.py --provider deepgram`. Each
check is one request to the gateway; README.md says how many reach Deepgram.
"""

import json

NOVA = "deepgram/nova-3"
AURA = "deepgram/aura-2"
SENTENCE = "This is a test of the narrator."
PROMPT = "Priya Deshmukh, Ahmedabad"


def checks(sdk):
    """The checks, as (name, check) pairs; `sdk` is openai_sdk.py, with its helpers."""
    require, transcribe, speak = sdk.require, sdk.transcribe, sdk.speak

    def lists(client):
        ids = {model.id for model in client.models.list()}
        require({"listen", "speak", NOVA, AURA} <= ids, "a model is missing")
        answer = client.get("/audio/voices", cast_to=object, options={"params": {"model": AURA}})
        voices = {voice["id"]: voice["languages"] for voice in answer["data"]}
        require(voices.get("thalia-en") == ["en"], "the voice thalia-en is missing")
        return f"{len(ids)} models, {len(voices)} voices"

    def hinted(clip, language, letters, first, last):
        def check(client):
            raw = transcribe(client, NOVA, clip, language=language)
            text = raw.parse().text
            require(sdk.answered_by(raw, NOVA), "another model answered")
            require(sdk.has_letters(text, first, last), f"the transcript is not in {letters}")
            return text.strip()

        return check

    def detected(clip, language):
        def check(client):
            raw = transcribe(client, NOVA, clip, response_format="verbose_json")
            answer = json.loads(raw.content)
            found = answer.get("language") or ""
            require(found.split("-")[0] == language, f"the language found is {found!r}")
            return f"{found}, {answer['text'].strip()}"

        return check

    def prompt(client):
        text = transcribe(client, NOVA, "en-names.wav", prompt=PROMPT).parse().text
        require("friday" in text.lower(), "the transcript is not of this clip")
        return text.strip()

    def timings(client):
        raw = transcribe(
            client,
            NOVA,
            "en-long.wav",
            language="en",
            response_format="verbose_json",
            timestamp_granularities=["word", "segment"],
        )
        answer = json.loads(raw.content)
        require(answer["duration"] and answer["duration"] > 5, "the duration is too short")
        require(answer["segments"], "no segments")
        require(answer["words"] and answer["words"][-1]["end"] > 5, "no word timings")
        segments, words = len(answer["segments"]), len(answer["words"])
        return f"{answer['duration']:.1f} s, {segments} segments, {words} words"

    def fallback(client):
        raw = transcribe(client, "listen", "en-weather.wav", language="en")
        require("mumbai" in raw.parse().text.lower(), "the transcript does not name the city")
        attempts = raw.headers["x-speakmux-attempts"]
        require("deepgram-rejected/nova-3 provider_auth" in attempts, "no rejected attempt")
        require(raw.headers["x-speakmux-provider"] == "deepgram", "the second target did not answer")
        return attempts

    def speech(response_format, starts, **options):
        def check(client):
            raw = speak(
                client, AURA, "thalia-en", SENTENCE, response_format=response_format, **options
            )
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
        audio = speak(client, AURA, "thalia-en", SENTENCE, response_format="pcm").content
        require(len(audio) > 24000 and len(audio) % 2 == 0, "not 16-bit PCM of any length")
        require(not audio.startswith(b"RIFF"), "the PCM has a WAV header")
        return f"{len(audio) / 48000:.1f} s at 24000 Hz"

    def alias(client):
        raw = speak(client, "speak", "narrator", SENTENCE)
        _, _, _, seconds = sdk.wav(raw.content)
        require(sdk.answered_by(raw, AURA), "another model answered")
        return f"{raw.headers['x-speakmux-attempts']}, {seconds:.1f} s"

    def unknown_voice(client):
        speak(client, AURA, "troy", SENTENCE)

    def too_fast(client):
        speak(client, AURA, "thalia-en", SENTENCE, speed=2.0)

    refused = sdk.refused
    bad_request = sdk.openai.BadRequestError
    return [
        ("model and voice lists", lists),
        ("English with a hint", hinted("en-weather.wav", "en", "Latin letters", "a", "z")),
        ("Hindi with a hint", hinted("hi-weather.wav", "hi", "Devanagari", "\u0900", "\u097f")),
        ("Gujarati with a hint", hinted("gu-weather.wav", "gu", "Gujarati", "\u0a80", "\u0aff")),
        ("English found", detected("en-weather.wav", "en")),
        ("Hindi found", detected("hi-weather.wav", "hi")),
        ("prompt as key terms", prompt),
        ("segment and word timings", timings),
        ("fallback after a rejected key", fallback),
        ("speech, WAV", speech("wav", b"RIFF")),
        ("speech, PCM", pcm),
        ("speech, MP3", speech("mp3", (b"ID3", b"\xff"))),
        ("speech, Opus", speech("opus", b"OggS")),
        ("speech, FLAC", speech("flac", b"fLaC")),
        ("speed 1.25", speech("wav", b"RIFF", speed=1.25)),
        ("alias narrator", alias),
        ("voice not in the table", refused(bad_request, "unsupported_capability", unknown_voice)),
        ("speed out of range", refused(bad_request, "unsupported_capability", too_fast)),
    ]
