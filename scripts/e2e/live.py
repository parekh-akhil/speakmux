"""Checks live transcription on a running speakmux gateway.

Clips of testdata/audio go to `/v1/realtime` at the speed of speech, as a
microphone would send them, and the words come back while they go. Each check
prints one line, `PASS` or `FAIL`, with the time to the first words. The script
stops at the first rate-limit answer and exits with 1 if any check failed. No
key is printed, and of a transcript only what a check says of it, unless
`--words` asks for the text.

It uses the Python standard library only, with a WebSocket client of its own
that knows no more than these checks need.

Environment:
  SPEAKMUX_E2E_BASE_URL     default http://127.0.0.1:8471/v1
  SPEAKMUX_E2E_GATEWAY_KEY  a gateway key, required
"""

import argparse
import base64
import json
import os
import socket
import struct
import sys
import threading
import time
import wave
from pathlib import Path
from urllib.parse import urlsplit

AUDIO = Path(__file__).resolve().parents[2] / "testdata" / "audio"
MODELS = {
    "deepgram": "deepgram/nova-3",
    "gemini": "gemini/gemini-transcribe-live-1",
    "gnani": "gnani/prisma-v3.0",
    "openai": "openai/gpt-live-transcribe",
}
# The chain whose first target has a key the provider rejects.
CHAINS = {
    "deepgram": "listen",
    "gemini": "listen-live",
    "gnani": "listen",
    "openai": "listen-live",
}
# Gnani gives each phrase whole, with no words before.
EARLY_WORDS = {"deepgram", "gemini", "openai"}
# OpenAI leaves the end of a phrase to the app.
NO_PAUSES = {"openai"}
DEVANAGARI = ("\u0900", "\u097f")
GUJARATI = ("\u0a80", "\u0aff")
PIECE_SECONDS = 0.1
PATIENCE_SECONDS = 20
TRANSCRIPTION = "conversation.item.input_audio_transcription."


class Failed(Exception):
    """A check that did not hold. Its text is safe to print."""


class RateLimited(Exception):
    """The provider answered that it has had enough."""


def require(condition, what):
    if not condition:
        raise Failed(what)


class Socket:
    """One WebSocket: text messages out, the JSON of text messages in."""

    def __init__(self, url, key):
        parts = urlsplit(url)
        require(parts.scheme == "http", "the base URL must start with http://")
        port = parts.port or 80
        self.stream = socket.create_connection((parts.hostname, port), PATIENCE_SECONDS)
        nonce = base64.b64encode(os.urandom(16)).decode()
        request = [
            f"GET {parts.path}/realtime?intent=transcription HTTP/1.1",
            f"Host: {parts.hostname}:{port}",
            "Upgrade: websocket",
            "Connection: Upgrade",
            f"Sec-WebSocket-Key: {nonce}",
            "Sec-WebSocket-Version: 13",
            f"Authorization: Bearer {key}",
        ]
        self.stream.sendall(("\r\n".join(request) + "\r\n\r\n").encode())
        self.reader = self.stream.makefile("rb")
        self.lock = threading.Lock()
        status = self.reader.readline().split(b" ")
        while self.reader.readline() not in (b"\r\n", b""):
            pass
        code = status[1].decode() if len(status) > 1 else "no status"
        require(code == "101", f"the gateway answered {code}, not an open WebSocket")

    def send(self, message):
        self._frame(0x1, json.dumps(message).encode())

    def close(self):
        self._frame(0x8, struct.pack("!H", 1000))

    def drop(self):
        """Goes away without a word, as an app that crashed."""
        self.stream.shutdown(socket.SHUT_RDWR)
        self.stream.close()

    def _frame(self, kind, data):
        mask = os.urandom(4)
        if len(data) < 126:
            head = struct.pack("!BB", 0x80 | kind, 0x80 | len(data))
        elif len(data) < 65536:
            head = struct.pack("!BBH", 0x80 | kind, 0x80 | 126, len(data))
        else:
            head = struct.pack("!BBQ", 0x80 | kind, 0x80 | 127, len(data))
        masked = bytes(byte ^ mask[at % 4] for at, byte in enumerate(data))
        with self.lock:
            self.stream.sendall(head + mask + masked)

    def _exactly(self, size):
        data = self.reader.read(size)
        require(len(data) == size, "the connection ended without a close")
        return data

    def events(self):
        """The messages of the gateway, until it closes the socket."""
        while True:
            first, second = self._exactly(2)
            size = second & 0x7F
            if size == 126:
                (size,) = struct.unpack("!H", self._exactly(2))
            elif size == 127:
                (size,) = struct.unpack("!Q", self._exactly(8))
            data = self._exactly(size)
            kind = first & 0x0F
            if kind == 0x8:
                return
            if kind == 0x9:
                self._frame(0xA, data)
            if kind == 0x1:
                require(first & 0x80, "the gateway split a message, which this script cannot read")
                yield json.loads(data)


class Session:
    """What the gateway said in one session."""

    def __init__(self, strict=True):
        # Whether the settled words must be the phrase. They may differ when
        # a phrase goes on in another session of the provider.
        self.strict = strict
        self.phrases = []
        self.settled = {}
        self.partials = 0
        self.opened = {}
        self.first = None
        self.began = None

    @property
    def text(self):
        return " ".join(phrase for phrase in self.phrases if phrase)

    def heard(self, event):
        kind = event["type"]
        if kind == "error":
            error = event["error"]
            if error.get("code") == "provider_quota":
                raise RateLimited
            raise Failed(f"the gateway sent an error: {error.get('code')}: {error.get('message')}")
        if kind == "session.updated":
            self.opened = event["speakmux"]
        words = kind == "speakmux.transcript.partial" or kind.startswith(TRANSCRIPTION)
        if words and self.first is None and self.began is not None:
            self.first = time.monotonic() - self.began
        if kind == "speakmux.transcript.partial":
            self.partials += 1
        elif kind == TRANSCRIPTION + "delta":
            item = event["item_id"]
            self.settled[item] = self.settled.get(item, "") + event["delta"]
        elif kind == TRANSCRIPTION + "completed":
            settled = self.settled.get(event["item_id"], "")
            same = settled == event["transcript"]
            require(same or not self.strict, "the settled words are not the phrase")
            self.phrases.append(event["transcript"])


def samples(clips, pause=0):
    """The rate and the samples of `clips`, with `pause` seconds of silence after each."""
    rate, sound = None, b""
    for name in clips:
        with wave.open(str(AUDIO / name)) as clip:
            rate = clip.getframerate()
            sound += clip.readframes(clip.getnframes())
        sound += bytes(2 * int(rate * pause))
    return rate, sound


def settings(model, rate, language, turns):
    transcription = {"model": model}
    if language:
        transcription["language"] = language
    sound = {
        "format": {"type": "audio/pcm", "rate": rate},
        "transcription": transcription,
        "turn_detection": turns,
    }
    return {
        "type": "session.update",
        "session": {"type": "transcription", "audio": {"input": sound}},
    }


def speak(line, rate, sound, seconds=None):
    """Sends `sound` at the speed of speech, or its first `seconds`."""
    piece = 2 * int(rate * PIECE_SECONDS)
    began = time.monotonic()
    for count, at in enumerate(range(0, len(sound), piece), 1):
        audio = base64.b64encode(sound[at : at + piece]).decode()
        line.send({"type": "input_audio_buffer.append", "audio": audio})
        spoken = count * PIECE_SECONDS
        time.sleep(max(0, began + spoken - time.monotonic()))
        if seconds is not None and spoken >= seconds:
            return


def transcribe(gateway, model, clips, language=None, phrases=None, pause=0):
    """One session over `clips`.

    Without `phrases` the app ends the one phrase, with a commit. With it the
    silences end them, and the session is over after that many.
    """
    rate, sound = samples(clips, pause)
    by_silence = phrases is not None
    turns = {"type": "server_vad", "silence_duration_ms": 500} if by_silence else None
    session = Session()
    line = Socket(*gateway)
    line.send(settings(model, rate, language, turns))
    broken = []

    def say():
        try:
            speak(line, rate, sound)
            if not by_silence:
                line.send({"type": "input_audio_buffer.commit"})
        except OSError:
            broken.append("the connection ended while the clip was sent")

    speaker = threading.Thread(target=say, daemon=True)
    closed = False
    for event in line.events():
        session.heard(event)
        if event["type"] == "session.updated":
            session.began = time.monotonic()
            speaker.start()
        done = len([phrase for phrase in session.phrases if phrase or not by_silence])
        if not closed and done >= (phrases or 1):
            line.close()
            closed = True
    require(closed, broken[0] if broken else "the gateway closed the session early")
    line.stream.close()
    return session


def sudden_close(gateway, provider):
    rate, sound = samples(["en-weather.wav"])
    line = Socket(*gateway)
    line.send(settings(MODELS[provider], rate, "en", None))
    for event in line.events():
        Session().heard(event)
        if event["type"] == "session.updated":
            break
    speak(line, rate, sound, seconds=1)
    line.drop()
    return None, "left after one second of speech"


def unknown_model(gateway, _provider):
    line = Socket(*gateway)
    line.send(settings("no-such/model", 16000, None, None))
    codes = []
    for event in line.events():
        if event["type"] == "error":
            # The socket stays open for other settings, so the app closes it.
            codes.append(event["error"]["code"])
            line.close()
    line.stream.close()
    require(codes == ["model_not_found"], f"the errors are {codes}")
    return None, "model_not_found, without a call to the provider"


def english(gateway, provider):
    session = transcribe(gateway, MODELS[provider], ["en-weather.wav"], "en")
    require("weather" in session.text.lower(), "the English clip gave other words")
    if provider in EARLY_WORDS:
        require(session.partials, "no words came before they were settled")
    return session, "one phrase, ended by the app"


def in_script(session, script, name):
    first, last = script
    require(any(first <= letter <= last for letter in session.text), f"no {name} letters came")
    return session


def hindi(gateway, provider):
    session = transcribe(gateway, MODELS[provider], ["hi-weather.wav"], "hi")
    return in_script(session, DEVANAGARI, "Devanagari"), "Hindi, named"


def hindi_found(gateway, provider):
    session = transcribe(gateway, MODELS[provider], ["hi-weather.wav"])
    return in_script(session, DEVANAGARI, "Devanagari"), "Hindi, not named"


def gujarati(gateway, provider):
    session = transcribe(gateway, MODELS[provider], ["gu-weather.wav"], "gu")
    return in_script(session, GUJARATI, "Gujarati"), "Gujarati, named"


def a_pause(gateway, provider):
    if provider in NO_PAUSES:
        return no_pauses(gateway, provider)
    clips = ["en-weather.wav", "en-numbers.wav"]
    session = transcribe(gateway, MODELS[provider], clips, "en", phrases=2, pause=3)
    require("weather" in session.phrases[0].lower(), "the first phrase has other words")
    return session, "two phrases, ended by the silences"


def no_pauses(gateway, provider):
    line = Socket(*gateway)
    line.send(settings(MODELS[provider], 16000, "en", {"type": "server_vad"}))
    codes = [event["error"]["code"] for event in line.events() if event["type"] == "error"]
    line.stream.close()
    require(codes == ["unsupported_capability"], f"the errors are {codes}")
    return None, "phrases that end at a pause are refused, without a call to the provider"


def fallback(gateway, provider):
    session = transcribe(gateway, CHAINS[provider], ["en-weather.wav"], "en")
    require(session.opened.get("provider") == provider, "another provider answered")
    require(session.opened.get("attempts") == 2, "the first target was not tried")
    return session, "the second target answered"


def long_session(gateway, provider, minutes):
    """One session of `minutes`, over the longest one the provider allows.

    The weather clip is said again and again with a pause after it, and every
    round must come back.
    """
    require(provider not in NO_PAUSES, "OpenAI's sessions last 60 minutes and end no phrases")
    rate, sound = samples(["en-weather.wav"], pause=4)
    round_seconds = len(sound) / 2 / rate
    rounds = int(minutes * 60 / round_seconds) + 1
    session = Session(strict=False)
    line = Socket(*gateway)
    turns = {"type": "server_vad", "silence_duration_ms": 500}
    line.send(settings(MODELS[provider], rate, "en", turns))

    def say():
        try:
            for _ in range(rounds):
                speak(line, rate, sound)
            line.close()
        except OSError:
            # The gateway said why before it closed the socket.
            pass

    speaker = threading.Thread(target=say, daemon=True)
    for event in line.events():
        session.heard(event)
        if event["type"] == "session.updated" and session.began is None:
            session.began = time.monotonic()
            speaker.start()
    speaker.join(PATIENCE_SECONDS)
    line.stream.close()
    heard = sum("weather" in phrase.lower() for phrase in session.phrases)
    require(heard >= rounds, f"{heard} of {rounds} phrases came back")
    return session, f"{heard} phrases in {rounds * round_seconds / 60:.0f} minutes, none missing"


CHECKS = [unknown_model, sudden_close, english, hindi, hindi_found, gujarati, a_pause, fallback]


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--provider", choices=sorted(MODELS), required=True)
    parser.add_argument("--pause", type=float, default=1.2, help="seconds before each check")
    parser.add_argument("--words", action="store_true", help="print the transcripts")
    parser.add_argument(
        "--long",
        type=float,
        metavar="MINUTES",
        help="only check one session of this length, such as 11 for Gemini or 16 for Gnani",
    )
    options = parser.parse_args()
    key = os.environ.get("SPEAKMUX_E2E_GATEWAY_KEY")
    if not key:
        sys.exit("set SPEAKMUX_E2E_GATEWAY_KEY to the key the gateway was started with")
    base = os.environ.get("SPEAKMUX_E2E_BASE_URL", "http://127.0.0.1:8471/v1").rstrip("/")
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8")

    checks = CHECKS
    if options.long:

        def long(gateway, provider):
            return long_session(gateway, provider, options.long)

        checks = [long]
    failed = 0
    for check in checks:
        time.sleep(options.pause)
        name = check.__name__.replace("_", " ")
        try:
            session, note = check((base, key), options.provider)
        except RateLimited:
            print(f"STOP  {name}: the provider's rate limit is reached; wait and start again")
            return 1
        except (Failed, OSError) as error:
            failed += 1
            print(f"FAIL  {name}: {error}")
            continue
        if session and session.first is not None:
            note += f"; first words after {session.first:.1f} s, {session.partials} early texts"
        print(f"PASS  {name}: {note}")
        if session and options.words:
            print(f"      {session.text}")
    print(f"{len(checks) - failed} of {len(checks)} checks passed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
