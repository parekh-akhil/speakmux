"""Calls a running speakmux gateway with the official OpenAI Python SDK.

The client is used as an OpenAI user would use it: only the base URL and the
key differ. Each check prints one line. The script stops at the first
rate-limit answer and exits with 1 if any check failed. No key is printed.

The checks of the gateway in front of Groq are in this file; those of the
gateway in front of Deepgram, of the Gemini API, of Gnani, of OpenAI and of
Sarvam are in checks_deepgram.py, checks_gemini.py, checks_gnani.py,
checks_openai.py and checks_sarvam.py, which use the helpers of this file.
`--provider` says which set to run, and must match the configuration the
gateway was started with (gateway.toml, deepgram.toml, gemini.toml,
gnani.toml, openai.toml or sarvam.toml).
`--stream` runs the checks of streamed speech in checks_stream.py instead, or
for OpenAI, which has no speech here, those of a clip's text as events.

Environment:
  SPEAKMUX_E2E_BASE_URL     default http://127.0.0.1:8471/v1
  SPEAKMUX_E2E_GATEWAY_KEY  a gateway key, required
"""

import argparse
import importlib
import os
import struct
import sys
import time
from pathlib import Path

import openai
from openai import OpenAI

AUDIO = Path(__file__).resolve().parents[2] / "testdata" / "audio"
WHISPER = "groq/whisper-large-v3"
TURBO = "groq/whisper-large-v3-turbo"
ORPHEUS = "groq/canopylabs/orpheus-v1-english"
ORPHEUS_ARABIC = "groq/canopylabs/orpheus-arabic-saudi"
LONG_TEXT = (
    "The first sentence of this text is here to take up some room. "
    "The second sentence does the same, and it is a little longer than the first one. "
    "The third sentence brings the text over the limit of a single request. "
    "The last sentence ends it."
)
ENGLISH = "This is a test of the narrator."
ARABIC = "\u0647\u0630\u0627 \u0627\u062e\u062a\u0628\u0627\u0631 \u0644\u0644\u0631\u0627\u0648\u064a."
HINDI = "\u092f\u0939 \u090f\u0915 \u092a\u0930\u0940\u0915\u094d\u0937\u0923 \u0939\u0948\u0964"


class Failed(Exception):
    """A check that did not hold. Its text is safe to print."""


def require(condition, what):
    if not condition:
        raise Failed(what)


def has_letters(text, first, last):
    """Whether `text` has a letter from `first` to `last`, such as a Devanagari one."""
    return any(first <= letter <= last for letter in text)


def wav(data):
    """Returns (channels, sample rate, bits, seconds) of a PCM WAV file."""
    require(data[:4] == b"RIFF" and data[8:12] == b"WAVE", "the answer is not a WAV file")
    at, layout = 12, None
    while at + 8 <= len(data):
        name, size = data[at : at + 4], struct.unpack("<I", data[at + 4 : at + 8])[0]
        if name == b"fmt ":
            _, channels, rate, _, _, bits = struct.unpack("<HHIIHH", data[at + 8 : at + 24])
            layout = (channels, rate, bits)
        if name == b"data":
            require(layout is not None, "the WAV file has no format before its data")
            size = min(size, len(data) - at - 8)
            channels, rate, bits = layout
            return channels, rate, bits, size / (rate * channels * bits // 8)
        at += 8 + size + size % 2
    raise Failed("the WAV file has no data")


def transcribe(client, model, clip, **options):
    with open(AUDIO / clip, "rb") as audio:
        return client.audio.transcriptions.with_raw_response.create(
            model=model, file=audio, **options
        )


def speak(client, model, voice, text, **options):
    return client.audio.speech.with_raw_response.create(
        model=model, voice=voice, input=text, **options
    )


def models(client):
    ids = {model.id for model in client.models.list()}
    require({"listen", "speak", WHISPER, TURBO, ORPHEUS} <= ids, "a model is missing")
    require(client.models.retrieve(WHISPER).id == WHISPER, "retrieve gave another model")
    return f"{len(ids)} models"


def voices(client):
    answer = client.get("/audio/voices", cast_to=object, options={"params": {"model": ORPHEUS}})
    ids = {voice["id"] for voice in answer["data"]}
    require("troy" in ids, "the voice troy is missing")
    return f"{len(ids)} voices"


def answered_by(raw, model):
    """Whether `model`, a `provider/model`, answered: the header names the model alone."""
    provider = raw.headers.get("x-speakmux-provider")
    return f"{provider}/{raw.headers.get('x-speakmux-model')}" == model


def weather(model):
    def check(client):
        raw = transcribe(client, model, "en-weather.wav")
        text = raw.parse().text
        require("mumbai" in text.lower(), "the transcript does not name the city")
        require(answered_by(raw, model), "another model answered")
        return text.strip()

    return check


def as_text(client):
    raw = transcribe(client, WHISPER, "en-weather.wav", response_format="text")
    text = raw.parse()
    require(isinstance(text, str) and "mumbai" in text.lower(), "no plain text came back")
    return text.strip()


def language_hint(client):
    text = transcribe(client, WHISPER, "hi-weather.wav", language="hi").parse().text
    require(has_letters(text, "\u0900", "\u097f"), "not in Devanagari")
    return f"{len(text)} characters in Devanagari"


def prompt(client):
    hint = "Priya Deshmukh, Ahmedabad"
    text = transcribe(client, WHISPER, "en-names.wav", prompt=hint).parse().text
    require("friday" in text.lower(), "the transcript is not of this clip")
    return text.strip()


def timings(client):
    answer = transcribe(
        client,
        WHISPER,
        "en-long.wav",
        response_format="verbose_json",
        timestamp_granularities=["word", "segment"],
    ).parse()
    require(answer.language == "english", "the language is not english")
    require(answer.duration > 5, "the duration is too short")
    require(answer.segments and answer.segments[0].avg_logprob is not None, "no segment score")
    require(answer.words and answer.words[-1].end > 5, "no word timings")
    return f"{answer.duration:.1f} s, {len(answer.segments)} segments, {len(answer.words)} words"


def fallback(client):
    raw = transcribe(client, "listen", "en-weather.wav")
    require("mumbai" in raw.parse().text.lower(), "the transcript does not name the city")
    require(raw.headers["x-speakmux-provider"] == "groq", "the second target did not answer")
    attempts = raw.headers["x-speakmux-attempts"]
    require("groq-rejected/whisper-large-v3 provider_auth" in attempts, "no rejected attempt")
    return attempts


def speech(model, voice):
    def check(client):
        raw = speak(client, model, voice, "This is a test.", response_format="wav")
        channels, rate, bits, seconds = wav(raw.content)
        require(raw.headers["content-type"] == "audio/wav", "wrong content type")
        require(seconds > 0.5, "the audio is too short")
        return f"{seconds:.1f} s, {rate} Hz, {bits} bit, {channels} channel"

    return check


def long_text(client):
    raw = speak(client, "speak", "troy", LONG_TEXT)
    _, _, _, seconds = wav(raw.content)
    attempts = raw.headers["x-speakmux-attempts"]
    require(" x" in attempts, "the text was not spoken in pieces")
    require(seconds > 8, "the audio is too short for the text")
    return f"{len(LONG_TEXT)} characters, {seconds:.1f} s, {attempts}"


def voiced(voice, text, model, language):
    """Speech from the chain `speak`: only `voice` and `input` are chosen."""

    def check(client):
        raw = speak(client, "speak", voice, text)
        _, _, _, seconds = wav(raw.content)
        require(answered_by(raw, model), "another model answered")
        require(raw.headers["x-speakmux-language"] == language, "another language was used")
        require(seconds > 0.5, "the audio is too short")
        return f"{raw.headers['x-speakmux-attempts']}, {seconds:.1f} s"

    return check


def aliases(client):
    answer = client.get("/audio/voices", cast_to=object, options={"params": {"model": "speak"}})
    require(answer["aliases"] == ["alloy", "narrator"], "the aliases are not listed")
    return ", ".join(answer["aliases"])


def instructions(client):
    raw = speak(client, ORPHEUS, "troy", "This is a test.", instructions="Speak slowly.")
    require(raw.headers.get("x-speakmux-ignored") == "instructions", "not reported as ignored")
    return "reported as ignored"


def refused(error, code, call):
    def check(client):
        try:
            call(client)
        except error as raised:
            require(raised.code == code, f"the code is {raised.code}")
            return f"{raised.status_code} {code}"
        raise Failed("the request was accepted")

    return check


def wrong_key(client):
    client.with_options(api_key="not-a-gateway-key").models.list()


def rejected_key(client):
    transcribe(client, "groq-rejected/whisper-large-v3-turbo", "en-weather.wav")


def hindi(client):
    speak(client, "speak", "narrator", HINDI)


def language_sent(client):
    # `language` is no field of the SDK: it goes in the body through extra_body.
    speak(client, "speak", "narrator", ENGLISH, extra_body={"language": "hi"})


CHECKS = [
    ("model list", models),
    ("voice list", voices),
    ("wrong gateway key", refused(openai.AuthenticationError, "invalid_api_key", wrong_key)),
    (
        "unknown model",
        refused(
            openai.NotFoundError,
            "model_not_found",
            lambda client: speak(client, "groq/nothing", "troy", "Hello."),
        ),
    ),
    (
        "format Groq lacks",
        refused(
            openai.BadRequestError,
            "unsupported_format",
            lambda client: speak(client, ORPHEUS, "troy", "Hello.", response_format="mp3"),
        ),
    ),
    ("transcription, whisper-large-v3", weather(WHISPER)),
    ("transcription, whisper-large-v3-turbo", weather(TURBO)),
    ("transcription as text", as_text),
    ("language hint", language_hint),
    ("prompt", prompt),
    ("segment and word timings", timings),
    ("fallback after a rejected key", fallback),
    (
        "rejected provider key",
        refused(openai.InternalServerError, "provider_auth", rejected_key),
    ),
    ("speech, English", speech(ORPHEUS, "troy")),
    ("speech, Arabic model", speech(ORPHEUS_ARABIC, "abdullah")),
    ("long text in pieces", long_text),
    ("instructions", instructions),
    ("aliases listed", aliases),
    ("alias narrator, English", voiced("narrator", ENGLISH, ORPHEUS, "en")),
    ("alias narrator, Arabic", voiced("narrator", ARABIC, ORPHEUS_ARABIC, "ar")),
    # The SDK requires `voice`; `openai.omit` leaves it out of the body.
    ("no voice, the chain's default", voiced(openai.omit, ENGLISH, ORPHEUS, "en")),
    ("alloy as an alias", voiced("alloy", ENGLISH, ORPHEUS, "en")),
    ("Hindi text", refused(openai.BadRequestError, "unsupported_language", hindi)),
    (
        "language in extra_body",
        refused(openai.BadRequestError, "unsupported_language", language_sent),
    ),
]


def run(client, name, check):
    """Runs one check, prints its line, and returns whether it passed."""
    try:
        print(f"PASS  {name}: {check(client)}")
        return True
    except openai.RateLimitError:
        print(f"STOP  {name}: rate limited")
        sys.exit(1)
    except Failed as failed:
        print(f"FAIL  {name}: {failed}")
    except openai.APIStatusError as error:
        print(f"FAIL  {name}: HTTP {error.status_code}, code {error.code}")
    except Exception as error:  # One broken check must not hide the others.
        print(f"FAIL  {name}: {type(error).__name__}")
    return False


def require_gateway(client):
    """Stops the run unless speakmux answers, before anything else is sent."""
    try:
        headers = client.models.with_raw_response.list().headers
    except openai.APIStatusError as error:
        headers = error.response.headers
    except openai.APIConnectionError:
        sys.exit("nothing answers at the base URL")
    if "x-speakmux-attempts" not in headers:
        sys.exit("the server at the base URL is not speakmux")


def checks_of(provider, stream):
    """The checks for the gateway in front of `provider`; with `stream`, those of streaming."""
    if stream and provider != "openai":
        return importlib.import_module("checks_stream").checks(sys.modules[__name__], provider)
    if provider == "groq":
        return CHECKS
    module = importlib.import_module(f"checks_{provider}")
    # The checks use the helpers of this file, which is passed to them.
    checks = module.streamed if stream else module.checks
    return checks(sys.modules[__name__])


def arguments():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument(
        "--provider",
        choices=["groq", "deepgram", "gemini", "gnani", "openai", "sarvam"],
        default="groq",
        help="the provider the gateway was started for (default: groq)",
    )
    parser.add_argument(
        "--pause",
        type=float,
        default=0.0,
        metavar="SECONDS",
        help="a wait before each check, to stay under a rate limit (default: 0)",
    )
    parser.add_argument(
        "--stream",
        action="store_true",
        help="check streamed speech instead, or for openai the text of a clip as events",
    )
    return parser.parse_args()


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    options = arguments()
    key = os.environ.get("SPEAKMUX_E2E_GATEWAY_KEY")
    if not key:
        sys.exit("SPEAKMUX_E2E_GATEWAY_KEY is not set")
    base_url = os.environ.get("SPEAKMUX_E2E_BASE_URL", "http://127.0.0.1:8471/v1")
    # No automatic retry: a check is one request, and a rate limit stops the run.
    client = OpenAI(base_url=base_url, api_key=key, max_retries=0, timeout=90)
    print(f"openai {openai.__version__}, {base_url}, {options.provider}")
    require_gateway(client)
    results = []
    for name, check in checks_of(options.provider, options.stream):
        time.sleep(options.pause)
        results.append(run(client, name, check))
    print(f"{sum(results)} of {len(results)} checks passed")
    sys.exit(0 if all(results) else 1)


if __name__ == "__main__":
    main()
