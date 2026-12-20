"""Runs every route of a live speakmux gateway through the web page's playground.

It signs in to the admin API with the admin password, as the web page does,
then for each route speaks a sentence or transcribes a sample clip through
`/admin/api/playground/`, and checks that Activity and Usage name the service
that answered and an estimated cost for it. It uses the standard library only
and never prints a key, the password or the session cookie. Each check prints
one line, PASS or FAIL; the exit code is 1 if any check failed.

Environment:
  SPEAKMUX_E2E_ADMIN_URL       default http://127.0.0.1:8471
  SPEAKMUX_E2E_ADMIN_PASSWORD  the admin password of that gateway, required
  SPEAKMUX_E2E_VOICE           the voice for a route whose services list none
"""

import http.cookiejar
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
from pathlib import Path

CLIP = Path(__file__).resolve().parents[2] / "testdata" / "audio" / "en-weather.wav"
SENTENCE = "The weather today is mild, with a light wind from the west."
WAIT_FOR_LOG_S = 15


class Failed(Exception):
    """A check that did not hold. Its text is safe to print."""


class Admin:
    """The admin API, signed in, with the headers the web page sends."""

    def __init__(self, base):
        self.base = base.rstrip("/")
        self.opener = urllib.request.build_opener(
            urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar())
        )

    def send(self, method, path, body=None, content_type=None):
        headers = {"X-Speakmux-Request": "1", "Origin": self.base}
        if content_type:
            headers["Content-Type"] = content_type
        request = urllib.request.Request(
            self.base + path, data=body, method=method, headers=headers
        )
        try:
            with self.opener.open(request, timeout=120) as response:
                return response.status, response.headers, response.read()
        except urllib.error.HTTPError as error:
            return error.code, error.headers, error.read()

    def json(self, method, path, value=None):
        body = None if value is None else json.dumps(value).encode()
        status, headers, data = self.send(method, path, body, "application/json")
        return status, headers, (json.loads(data) if data else None)


def error_text(data):
    """The message of an error answer, without echoing anything long."""
    try:
        message = json.loads(data).get("error", {}).get("message", "")
    except (ValueError, AttributeError):
        message = ""
    return message[:200] or "no message"


def multipart(fields, file_name, file_bytes):
    """A multipart/form-data body with text fields and one WAV file."""
    boundary = uuid.uuid4().hex
    parts = []
    for name, value in fields:
        parts.append(
            f'--{boundary}\r\nContent-Disposition: form-data; name="{name}"\r\n\r\n{value}\r\n'.encode()
        )
    parts.append(
        (
            f'--{boundary}\r\nContent-Disposition: form-data; name="file"; filename="{file_name}"\r\n'
            "Content-Type: audio/wav\r\n\r\n"
        ).encode()
        + file_bytes
        + b"\r\n"
    )
    parts.append(f"--{boundary}--\r\n".encode())
    return b"".join(parts), f"multipart/form-data; boundary={boundary}"


def speak(admin, route):
    status, _, voices = admin.json(
        "GET", "/admin/api/playground/voices?" + urllib.parse.urlencode({"model": route})
    )
    if status != 200:
        raise Failed(f"the voices of {route} answered {status}")
    entries = voices.get("data", [])
    listed = [v for e in entries for v in (e.get("voices", [e]) if "target" in e else [e])]
    voice = listed[0]["id"] if listed else os.environ.get("SPEAKMUX_E2E_VOICE")
    if not voice:
        raise Failed(f"{route} lists no voice; set SPEAKMUX_E2E_VOICE to one it has")
    body = {"model": route, "input": SENTENCE, "voice": voice}
    status, headers, data = admin.send(
        "POST", "/admin/api/playground/speech", json.dumps(body).encode(), "application/json"
    )
    if status != 200:
        raise Failed(f"speech through {route} answered {status}: {error_text(data)}")
    if len(data) < 1000:
        raise Failed(f"speech through {route} is only {len(data)} bytes")
    return headers


def transcribe(admin, route):
    body, content_type = multipart(
        [("model", route), ("response_format", "verbose_json")], CLIP.name, CLIP.read_bytes()
    )
    status, headers, data = admin.send(
        "POST", "/admin/api/playground/transcriptions", body, content_type
    )
    if status != 200:
        raise Failed(f"a transcription through {route} answered {status}: {error_text(data)}")
    text = json.loads(data).get("text", "").strip().lower()
    if "weather" not in text:
        raise Failed(f"the transcript through {route} does not say 'weather'")
    return headers


def logged(admin, route, side, since):
    """The Activity row of the newest playground request to `route`."""
    query = urllib.parse.urlencode({"from": since, "side": side, "source": "playground"})
    deadline = time.monotonic() + WAIT_FOR_LOG_S
    while True:
        status, _, page = admin.json("GET", f"/admin/api/activity?{query}")
        if status != 200:
            raise Failed(f"Activity answered {status}")
        rows = [row for row in page.get("items", []) if row.get("route") == route]
        if rows:
            return rows[0]
        if time.monotonic() > deadline:
            raise Failed(f"Activity shows no request to {route}")
        time.sleep(1)


def check_row(row, headers, route):
    service = row.get("service")
    if row.get("outcome") != "ok":
        raise Failed(f"Activity says the request to {route} was {row.get('outcome')}")
    if not service:
        raise Failed(f"Activity names no service for {route}")
    answered = headers.get("x-speakmux-provider")
    if answered and answered != service:
        raise Failed(f"Activity names {service}, the answer named {answered}")
    if row.get("cost_usd") is None:
        return f"{service}, no price listed for {row.get('answered_model')}"
    return f"{service}, ${row['cost_usd']:.6f}"


def main():
    base = os.environ.get("SPEAKMUX_E2E_ADMIN_URL", "http://127.0.0.1:8471")
    password = os.environ.get("SPEAKMUX_E2E_ADMIN_PASSWORD")
    if not password:
        print("Set SPEAKMUX_E2E_ADMIN_PASSWORD to the admin password of the gateway.")
        return 2
    admin = Admin(base)
    status, _, _ = admin.json("POST", "/admin/api/sign-in", {"password": password})
    if status != 204 and status != 200:
        print(f"FAIL  sign in: the gateway answered {status}")
        return 1
    print("PASS  sign in")

    since = int(time.time()) - 1
    status, _, routes = admin.json("GET", "/admin/api/routes")
    if status != 200 or not routes:
        print(f"FAIL  routes: the gateway answered {status} with {len(routes or [])} routes")
        return 1

    failed = 0
    for route in routes:
        name, kind = route["name"], route["kind"]
        try:
            if kind == "tts":
                headers = speak(admin, name)
            elif kind == "stt":
                headers = transcribe(admin, name)
            else:
                print(f"SKIP  {name}: a {kind} route")
                continue
            print(f"PASS  {kind} {name}")
            print(
                f"PASS  Activity for {name}: {check_row(logged(admin, name, kind, since), headers, name)}"
            )
        except Failed as failure:
            failed += 1
            print(f"FAIL  {kind} {name}: {failure}")

    status, _, usage = admin.json("GET", f"/admin/api/usage?from={since}")
    services = {group.get("service") for group in (usage or {}).get("by_service", [])}
    if status != 200 or not (services - {None}):
        failed += 1
        print("FAIL  Usage names no service for this run")
    else:
        total = usage["total"]
        print(
            f"PASS  Usage: {total['requests']} requests, "
            f"{', '.join(sorted(s for s in services if s))}, ${total['cost_usd']:.6f}"
        )

    admin.send("POST", "/admin/api/sign-out")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
