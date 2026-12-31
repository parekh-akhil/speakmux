"""The checks of streamed speech, for the gateway in front of any provider that speaks.

Run them with `python scripts/e2e/openai_sdk.py --provider deepgram --stream`, with the
gateway started as for the checks without `--stream`. Each check is one request to the
gateway and prints when the first sound and the last came; README.md says what they send.
"""

import base64
import json
import time

SHORT = "The quick brown fox jumps over the lazy dog, and the dog does not mind at all."
SENTENCE = "The slow train follows the river past the old mill and the empty station. "

# For each provider: the model, a voice, the formats that stream besides WAV, whether the
# provider sends audio while it makes it, and a length over its limit for one request, or None.
SPEAKERS = {
    "groq": ("groq/canopylabs/orpheus-v1-english", "troy", [], False, 400),
    "deepgram": ("deepgram/aura-2", "thalia-en", ["pcm", "mp3", "opus", "flac"], True, 2100),
    "gemini": ("gemini/gemini-3.8-flash-tts", "Kore", ["pcm"], True, None),
    "gnani": ("gnani/timbre-v3.0", "Avinash", ["pcm", "mp3"], True, 2100),
    "sarvam": ("sarvam/bulbul:v4-flash", "shubh_enhi_ads", ["pcm", "mp3", "opus", "flac"], True, 2600),
}
STARTS = {"wav": b"RIFF", "opus": b"OggS", "flac": b"fLaC"}


def checks(sdk, provider):
    """The checks, as (name, check) pairs; `sdk` is openai_sdk.py, with its helpers."""
    model, voice, formats, as_made, over = SPEAKERS[provider]
    require = sdk.require
    expected = "provider" if as_made else "pieces"

    def streaming(client, text, response_format, stream_format):
        return client.audio.speech.with_streaming_response.create(
            model=model,
            voice=voice,
            input=text,
            response_format=response_format,
            stream_format=stream_format,
        )

    def told(answer):
        require(sdk.answered_by(answer, model), "another model answered")
        streamed = answer.headers.get("x-speakmux-streamed")
        require(streamed == expected, f"the answer says it comes as `{streamed}`")

    def times(first, last, size, pieces):
        return (
            f"first sound after {first:.2f} s, all after {last:.2f} s, "
            f"{size} bytes in {pieces} pieces"
        )

    def sound(text, response_format, in_time):
        def check(client):
            began = time.monotonic()
            first, pieces, audio = None, 0, b""
            with streaming(client, text, response_format, "audio") as answer:
                told(answer)
                for piece in answer.iter_bytes():
                    first = first or time.monotonic() - began
                    pieces += 1
                    audio += piece
            last = time.monotonic() - began
            require(audio.startswith(STARTS.get(response_format, b"")), f"not {response_format}")
            if response_format == "wav":
                channels, rate, bits, seconds = sdk.wav(audio)
                require(seconds > 1 and (channels, bits) == (1, 16), "the WAV file is not whole")
                require(audio.count(b"WAVEfmt ") == 1, "there is a second header in the audio")
            if in_time:
                require(first < 0.8 * last, "the first sound came only when the speech was done")
            return times(first, last, len(audio), pieces)

        return check

    def events(client):
        began = time.monotonic()
        first, audio, done, deltas = None, b"", None, 0
        with streaming(client, SHORT, "pcm" if provider != "groq" else "wav", "sse") as answer:
            told(answer)
            for line in answer.iter_lines():
                if not line.startswith("data: "):
                    continue
                event = json.loads(line[6:])
                require(done is None, "an event came after speech.audio.done")
                require(event["type"] != "error", "the speech broke off")
                if event["type"] == "speech.audio.delta":
                    first = first or time.monotonic() - began
                    deltas += 1
                    audio += base64.b64decode(event["audio"])
                elif event["type"] == "speech.audio.done":
                    done = event
        require(audio and done is not None, "the speech has no audio or no end")
        if provider == "gemini":
            require(done["usage"]["output_tokens"] > 0, "the last event has no tokens")
        return times(first, time.monotonic() - began, len(audio), deltas)

    def left_early(client):
        with streaming(client, SENTENCE * 8, "wav", "audio") as answer:
            next(answer.iter_bytes())
        return "closed after the first piece"

    # A provider may make a short text faster than it can be sent, so only the longer
    # one has to be heard before it is done.
    longer = SENTENCE * 8 if as_made else SENTENCE * 5
    found = [
        ("short text, WAV", sound(SHORT, "wav", False)),
        ("longer text, WAV", sound(longer, "wav", True)),
        ("events", events),
        ("a client that leaves", left_early),
    ]
    found += [(f"short text, {name}", sound(SHORT, name, False)) for name in formats]
    if over and as_made:
        text = SENTENCE * (over // len(SENTENCE) + 1)
        found.append(("text over the limit, in two calls", sound(text, "wav", True)))
    return found
