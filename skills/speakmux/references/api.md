# Connect an app to speakmux

speakmux answers OpenAI's audio endpoints. An app that uses an OpenAI SDK needs three values changed.

| Value | What to set |
| --- | --- |
| Base URL | `base_url` of `speakmux status --json`, by default `http://127.0.0.1:8080/v1` |
| API key | A key of speakmux's own, one for each app. Never a provider's key |
| Model | `default-stt` or `default-tts`: routes, so the user can change the provider later without touching the code. `speakmux models` lists all names |

## The key

`speakmux key create` prints the key once. Put it straight into the place where the app reads its secrets, so that it
stays out of the chat. Ask first. In a git repository, `git check-ignore .env` must print the name: if it does not, add
`.env` to `.gitignore` before you write to it. Use the names of variables that the app reads already, if it has some:

```sh
printf 'SPEAKMUX_BASE_URL=%s\nSPEAKMUX_API_KEY=%s\n' \
  "$(speakmux status --json | grep -o 'http://[^"]*/v1')" \
  "$(speakmux key create my-app | grep -o 'smx_[0-9a-f]*')" >> .env
chmod 600 .env
```

In PowerShell:

```powershell
"SPEAKMUX_BASE_URL=" + (speakmux status --json | Out-String | ConvertFrom-Json).base_url | Add-Content .env
"SPEAKMUX_API_KEY=" + (speakmux key create my-app | Select-String 'smx_[0-9a-f]+').Matches.Value | Add-Content .env
```

The gateway must run for this, since its port is not always 8080. `speakmux key remove my-app` takes the key away
again. Do not write a key into source code.

## Python

```python
import os
from openai import OpenAI

client = OpenAI(
    base_url=os.environ["SPEAKMUX_BASE_URL"],
    api_key=os.environ["SPEAKMUX_API_KEY"],
    max_retries=0,  # speakmux retries and falls back itself
)

speech = client.audio.speech.create(
    model="default-tts", voice="default", input="Hello.", response_format="wav"
)
speech.write_to_file("hello.wav")

with open("hello.wav", "rb") as clip:
    print(client.audio.transcriptions.create(model="default-stt", file=clip).text)
```

## curl

```sh
curl --fail-with-body "$SPEAKMUX_BASE_URL/audio/transcriptions" \
  -H "Authorization: Bearer $SPEAKMUX_API_KEY" -F file=@hello.wav -F model=default-stt

curl --fail-with-body "$SPEAKMUX_BASE_URL/audio/speech" \
  -H "Authorization: Bearer $SPEAKMUX_API_KEY" -H "Content-Type: application/json" \
  -d '{"model": "default-tts", "voice": "default", "input": "Hello."}' -o hello.wav
```

## Know before you write the code

- **Formats differ by provider.** WAV works everywhere and is the default. A model on this computer gives only `wav` and
  `pcm`, and reads WAV, MP3, FLAC and Ogg Vorbis.
- **`verbose_json` and timings** need a provider that has them. Models on this computer do not.
- **A web page cannot call it from the browser:** there are no CORS headers, and the key would be public. Call it from
  the app's server.
- **From a container**, `127.0.0.1` is the container itself. Do not open the gateway to the network to get around that
  without the user's yes. On Linux, `--network host` lets one container reach it.
- **Errors** look like OpenAI's: `{"error": {"code": ..., "message": ..., "param": ...}}`. Decide by `code`.

| Code | Cause |
| --- | --- |
| `invalid_api_key` | A provider's key was sent, or none. Use a key of `speakmux key create` |
| `model_not_found` | An OpenAI name such as `tts-1`, or a route that is not there. See `speakmux models` |
| `unsupported_format`, `unsupported_language`, `unsupported_capability` | The model behind the route cannot do that. Ask for less, or use another model |
| `provider_auth` | The provider refuses the user's key. They correct it with `speakmux provider add` |
| `provider_quota` | Out of quota. Wait for `Retry-After`, or add a second provider to the route |
| `provider_timeout` | The recording is long: over about five minutes with a model on this computer. Send parts, or raise the route's `deadline_ms` |
| `provider_error` | The provider failed. A model on this computer gives it for a language it does not know |

Streaming, live transcription over a WebSocket and every field are in
[docs/api.md](https://github.com/parekh-akhil/speakmux/blob/main/docs/api.md).
