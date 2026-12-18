# End-to-end run with the OpenAI Python SDK

`openai_sdk.py` calls a running speakmux gateway with the official OpenAI
Python SDK, as any OpenAI user would: only the base URL and the key differ.
The gateway passes the calls on to Groq, so the run needs a Groq key and uses
some of its quota. It is started by hand and never in CI.

The script checks:

- the lists of models and voices;
- the errors for a wrong gateway key, an unknown model and a format Groq does
  not have, none of which reaches Groq;
- transcription with both Whisper models, as plain text, with a language, with
  a prompt, and with segment and word timings;
- the fallback of a chain whose first target has a key Groq rejects, and the
  error when there is no other target;
- speech with both Orpheus models, text long enough to be spoken in two
  pieces, and the report of a field Groq ignores;
- voices and languages: the alias `narrator` speaks English text through the
  chain `speak` and Arabic text through `speak-arabic`, with only `input`
  changed; a request with no `voice` gets the chain's `default_voice`;
  `alloy` is an alias; Hindi text, which no model of `gateway.toml` speaks,
  is refused with `unsupported_language`, and so is a `language` sent through
  the SDK's `extra_body`. Neither refusal reaches Groq.

The SDK has no `language` field for speech: the script sends it with
`extra_body={"language": "hi"}`, which the SDK merges into the JSON body. The
SDK requires `voice` as an argument; `voice=openai.omit` leaves it out of the
body, and `voice=None` sends `null`, which the gateway takes as not sent.

It prints one line per check, `PASS` or `FAIL`, and no key. It exits with 0 when
every check passed and with 1 otherwise.

One run makes about eighteen requests to Groq, two of them with the rejected
key. The script stops at the first rate-limit answer. Wait before you start it
again.

## Before the first run

Accept the terms of both Orpheus models in the Groq console, as
[the page about Groq](../../docs/providers/groq.md#accept-the-model-terms-first)
says.

Create a virtual environment outside the repository and install the SDK in it.
Run every command on this page in the root of the repository:

```sh
python -m venv ~/speakmux-e2e
. ~/speakmux-e2e/bin/activate
python -m pip install -r scripts/e2e/requirements.txt
```

On Windows, in PowerShell, the second line is
`& ~/speakmux-e2e/Scripts/Activate.ps1`.

## The environment variables

| Variable | Needed by | Value |
| --- | --- | --- |
| `GROQ_API_KEY` | The gateway | Your Groq key |
| `SPEAKMUX_E2E_REJECTED_KEY` | The gateway | Any text that is not a Groq key, such as `not-a-groq-key`. Groq must reject it |
| `SPEAKMUX_E2E_GATEWAY_KEY` | The gateway and the script | A key you make up for this run. Both need the same value |
| `SPEAKMUX_E2E_BASE_URL` | The script | Only when the gateway is not at `http://127.0.0.1:8471/v1`, the address `gateway.toml` sets |

Set them in the shell. Do not write a key in a file of the repository.

## Run it

Start the gateway in one terminal, with its three variables set:

```sh
cargo run -p speakmux -- serve --config scripts/e2e/gateway.toml
```

It logs `speakmux is listening` with its address. If the port is taken, the
gateway says so and stops: change `listen` in `gateway.toml`, and set
`SPEAKMUX_E2E_BASE_URL` to match.

Then run the script in a second terminal, with the virtual environment active
and `SPEAKMUX_E2E_GATEWAY_KEY` set:

```sh
python scripts/e2e/openai_sdk.py
```

The script first checks that the server at the base URL is speakmux, and stops
if it is not. Stop the gateway with Ctrl+C when the run is over.
