# Troubleshooting

Find the message you see on this page. It has the messages people are most likely to meet, with what to do about
each. In a message here, `...` stands for a part that differs, such as the path of your settings file.

## Start here

Three commands find most problems, and none of them costs anything:

```sh
speakmux status          # does it run, where, and what waits for you
speakmux provider test   # does each provider still take its key
speakmux logs            # what happened to each request
```

**Health check** on the web page shows the same for each route: which services rest, and when each is back.

When an app gets an error, look at two things in the answer:

- **`code`** in the body, such as `provider_auth`. The table under [A request fails](#a-request-fails) goes by it.
- **`X-Speakmux-Attempts`** in the headers. It lists each provider that was tried and how it went. When it is empty,
  the request itself was at fault and no provider was asked.

speakmux never passes a provider's own words to an app. To read them, put this in the settings file, run
`speakmux restart`, send the request again and look in the log:

```toml
[server]
log_provider_messages = true
```

## Installing it

| What you see | What to do |
| --- | --- |
| The terminal does not know `speakmux` | Open a new terminal. If that does not help, the folder of the program is not in your `PATH`: `~/.local/bin` on Linux and macOS, `%LOCALAPPDATA%\Programs\speakmux` on Windows. The [install line](install.md) shows what to add at its end, or asks to add it on Windows |
| `Your terminal still finds another one first: ...` | An older `speakmux` is in a folder that comes earlier in your `PATH`. Delete it, or start the new one by its whole path |
| `the download is not the file of the release: its checksum is another one` | The file was damaged or changed on the way, and nothing was installed. Try again, from another network if it goes on |
| `it needs glibc, which this system does not have` | Alpine Linux and a few others use another library. Use [the Docker image](docker.md) |
| Windows says that it protected your PC | The program is not signed. [Check the file](install.md#check-the-download), then choose **More info** and **Run anyway** |
| macOS holds the program back, or it ends at once with `killed` | It is not signed with an Apple certificate, and a browser downloaded it. [install.md](install.md#macos) has the command that allows it |
| Linux names a missing `GLIBC_` version | Your system has a glibc older than 2.35. Use a newer system or [the Docker image](docker.md) |
| `this system has no root certificates, ...: install the package ca-certificates` | Install that package. A very small system or a bare container often lacks it |

## Starting it

| What you see | What to do |
| --- | --- |
| `speakmux is not running. Start it with speakmux start.` | Run `speakmux start`. If it stops again, `speakmux logs` says why |
| `speakmux is not set up yet.` | Run `speakmux setup` |
| `this folder has a config.toml: add --config config.toml to use it` | speakmux reads the file in its home folder, not the one in the current folder. Add the option, in every command. See [Which settings file](commands.md#which-settings-file) |
| `the server could not listen on 127.0.0.1:8080: ...` | Another program has the port. Give `listen` in [`[server]`](configuration.md#server) another one, such as `"127.0.0.1:8081"`, and change the base URL of your apps |
| `speakmux already runs with this file` | One is running already. Use it, or run `speakmux stop` first |
| `these keys come from environment variables, which a gateway in the background does not have` | Run `speakmux provider import-keys` in a terminal that has the variables. Or run `speakmux serve`, which uses those of its terminal |
| `environment variable ... is not set or is empty` | Set it in the terminal that runs `speakmux serve`, or keep the key in `secrets.toml` with `speakmux provider add` |
| `authentication is on ... and no gateway key is listed` | Make a key with `speakmux key create my-app`, or list one in [`[server.auth]`](configuration.md#serverauth) |
| `the secrets file may be read or changed by others than its owner` | Run the `chmod 600` command that the message gives |
| `the store ... was written by a newer speakmux` | You went back to an older version, and it cannot read the newer usage log. Use the newer one, or put back the copy of `.speakmux` that you made [before the update](install.md#update) |
| It stops when you sign out of a Linux server | Run `loginctl enable-linger`. See [`speakmux start`](commands.md#speakmux-start) |

`speakmux check-config` lists every problem of the settings file at once, with its line.

**You changed the settings file and nothing happened.** speakmux reads the file when it starts. Run
`speakmux restart`, which checks the file first and leaves the running gateway alone when it finds a mistake, or
choose **Health check** and **Reload from file** on the web page.

## A request fails

| `code` | What it means here | What to do |
| --- | --- | --- |
| `invalid_api_key` | The app sent no speakmux key, or a wrong one | Send a key from `speakmux key create`. A provider's own key, such as one from Groq, does not work here |
| `not_found` | The address is wrong | End the base URL with `/v1`: `http://127.0.0.1:8080/v1` |
| `model_not_found` | No route and no model has that name | Take a name from `speakmux models`. OpenAI's names, such as `tts-1`, work only when you give a route that name |
| `chain_kind_mismatch` | The route is for the other direction | Use a speech-to-text route to transcribe and a text-to-speech route to speak |
| `provider_auth` | The provider refused **its** key, not yours | Run `speakmux provider test`, and add a new key with `speakmux provider add`. The old one is tried again only after ten minutes |
| `provider_quota` | The provider's limit is reached, or its credit is used up | Wait for the time in `Retry-After`, add [another key](commands.md#speakmux-provider), or put another provider in the route |
| `provider_timeout` | Nobody answered before the deadline | Try again. For long recordings and texts, raise [`deadline_ms`](configuration.md) of the route |
| `chain_exhausted` | Every provider of the route failed, for different reasons | Read `X-Speakmux-Attempts`: it has the reason of each |
| `provider_error` | The provider failed, or could not be reached | Look in the log. Behind a company proxy, see [proxies.md](proxies.md#when-a-proxy-fails) |
| `forbidden_host` | Sign-in for apps is off, and the request came under another name than this computer's | Call it as `localhost` or `127.0.0.1`, or turn on [`[server.auth]`](configuration.md#serverauth) |

[api.md](api.md#errors) has every code with its status.

## Speech

**`unsupported_capability`, with `voice` as the field at fault.** The provider has no voice of that name. OpenAI's
names, such as `alloy`, work only where you made a [voice alias](configuration.md#voices) for them.
`speakmux voices` lists the voices of your route.

**The file does not play, or your app expected MP3.** OpenAI sends MP3 when an app names no format, and speakmux
sends WAV, because many providers have no MP3. Send `response_format`, or set `default_speech_format` in
[`[server]`](configuration.md#server).

**`unsupported_format`.** The provider does not make that format. Groq makes WAV only, Gemini and a model on this
computer WAV and PCM. Ask for WAV, or put a provider that makes the format in the route.

**Every speech request to Groq fails with `invalid_request`.** The terms of the Orpheus models are not accepted yet.
An administrator of your Groq account [accepts them in Groq's console](providers/groq.md#accept-the-model-terms-first).

**`unsupported_capability` for a speed.** Groq and Gemini have no speaking speed, and the others take only a certain
range. [The API guide](api.md#post-v1audiospeech) has the range of each.

**`input_too_large` for a long text in MP3 or Opus.** speakmux speaks a long text in pieces and joins them, which
works for WAV and PCM only.

## Recordings

**`unsupported_capability` when you ask for word times or segments.** Not every provider gives them. Groq and
Deepgram give both, Sarvam one of them in a request, Gemini words only, and Gnani, OpenAI and the models on this computer neither. Put one that has
them in the route, or ask for the text alone (`response_format` `json`). [KNOWN_ISSUES.md](../KNOWN_ISSUES.md)
says why.

**`input_too_large` for a recording.** The largest request is 25 MiB; `max_request_bytes` in
[`[server]`](configuration.md#server) raises it. A provider may take less: Gemini about 15 MB, Groq and OpenAI 25 MB,
and [Gnani](../KNOWN_ISSUES.md#gnani-takes-clips-of-at-most-30-seconds) and
[Sarvam](../KNOWN_ISSUES.md#sarvam-takes-clips-of-at-most-30-seconds) 30 seconds.

**The text comes back in the wrong language, or makes no sense.** Send `language`, such as `gu`. Deepgram does not
detect every language by itself: Gujarati is [one it does not](providers/deepgram.md#without-a-language). On this
computer, Whisper cannot write Gujarati and Parakeet can write neither Gujarati nor Hindi;
[Omnilingual](providers/local.md#speech-to-text) can write both.

**Gnani answers `provider_quota` for the second of two requests.** It takes
[one request at a time](../KNOWN_ISSUES.md#gnani-allows-one-request-at-a-time) on a key. Add a second key, or put
another provider after it.

**A live transcription loses a few words in a long phrase.** That is a
[known limit](../KNOWN_ISSUES.md#a-phrase-over-30-seconds-can-lose-words-where-two-sessions-meet), when someone
speaks for more than 30 seconds without a pause while the provider's session changes.

## Models on this computer

| What you see | What to do |
| --- | --- |
| `the model is not on this computer; speakmux model get downloads it` | Run that command with the name of the model, such as `speakmux model get whisper-turbo` |
| `this speakmux was built without speech on this computer` | You have a `lite` download, or built it without `--features local-speech`. Take the [full download](install.md) |
| `a model on this computer reads WAV, MP3, FLAC and Ogg Vorbis, and this is none of them` | Convert the recording. Opus, M4A and WebM are not read |
| `the disk has ... free and the download needs ...` | Make room, or name a folder on another disk with [`models_dir`](configuration.md#local) |
| `the connection ended before the file did` | Run the same command again: it goes on where it stopped |
| `the file that came is not the one speakmux expects, so it was not kept` | Try again later. If it happens twice, tell us in an issue |
| `a file is missing or was changed` | Run `speakmux model get` with the name of the model again |
| `the model repeated itself, so its transcript is not usable` | Use another model. It happens when a model does not know the language of the recording |
| A long recording ends with `provider_timeout` | Raise `deadline_ms` of the route: an hour of speech takes minutes. See [Time and memory](providers/local.md#time-and-memory) |

The first request after a while is slow because the model is loaded first. `keep_loaded_minutes` in
[`[local]`](configuration.md#local) keeps it longer.

## Docker

| What you see | What to do |
| --- | --- |
| The settings are gone after an update | The container ran without `--volume speakmux:/data`. [docker.md](docker.md#what-it-keeps) says what the volume keeps |
| Safari does not stay signed in | Use Chrome, Edge or Firefox for the web page, or put HTTPS in front of it |
| It cannot reach a server on your computer | Inside the container, `127.0.0.1` is the container. [docker.md](docker.md#who-can-reach-it) has the address to use |
| `speakmux start`, `stop` or `logs` does not help | Docker starts and stops it. Use `docker start speakmux`, `docker stop speakmux` and `docker logs speakmux` |

## The web page

**You forgot the password.** `speakmux admin reset-password` sets a new one and signs out every browser.

**`the setup link is wrong, used or older than an hour`.** `speakmux web` gives a new one.

**`the admin API answers only this computer`.** Open the page as `http://localhost:8080` or `http://127.0.0.1:8080`
in a browser on the same computer, not by the computer's name and not through a proxy. To open it to others, read
[Before you expose the gateway to a network](configuration.md#before-you-expose-the-gateway-to-a-network) first.

**The microphone does not start.** Browsers allow it only on a page that is opened on this computer or over HTTPS.

**`the configuration file has changed since the page read it`.** Someone edited the file by hand. Choose
**Health check** and **Reload from file**, then make your change again.

## Still stuck?

[Open an issue](https://github.com/parekh-akhil/speakmux/issues/new/choose) with the bug report form. It helps to add:

- the version, from `speakmux --version`, and your system;
- what `speakmux status` says;
- the lines of `speakmux logs` for the request that failed.

The log holds no key. Look through your settings file before you paste any of it, and take out keys and passwords.
To report a security problem, use the private form that [SECURITY.md](../SECURITY.md) describes, not an issue.
