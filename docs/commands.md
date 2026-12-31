# The commands

`speakmux` is one program: it is the gateway, and it holds the commands that look after it. Every
command has help with examples: `speakmux help`, `speakmux status --help` and `speakmux status help`
all work. After a command that is wrong or unfinished, the help of that command follows the problem.

| Command | What it does |
| --- | --- |
| `speakmux setup` | Sets everything up, step by step |
| `speakmux provider add` | Adds a provider, or another key for one, and tests the key first |
| `speakmux provider list`, `test`, `remove` | Shows the providers, tests their keys at no cost, takes one out |
| `speakmux provider import-keys` | Copies keys from this terminal's environment variables into `secrets.toml` |
| `speakmux provider passthrough`, `speakmux key passthrough` | Whether apps reach a provider's own API, and which app may |
| `speakmux proxy add`, `list`, `use`, `remove` | The proxies that calls to providers go through |
| `speakmux metrics on`, `off`, `status`, `key` | Numbers for your own monitoring tool |
| `speakmux telemetry show`, `on`, `off` | Usage counts for the project, off unless you turn them on |
| `speakmux model list`, `get`, `remove` | The speech models on this computer |
| `speakmux voice clone`, `list`, `delete` | Voices made from a recording of someone. `clone` **may be a paid call** |
| `speakmux key create`, `list`, `remove` | The keys your apps use |
| `speakmux models`, `voices` | What an app can name as its model and its voice |
| `speakmux say`, `transcribe` | Speaks a text into a file, and writes down what is said in one. **Paid calls** |
| `speakmux usage` | How much was used, and what it cost |
| `speakmux start` | Starts the gateway in the background |
| `speakmux restart` | Checks the settings, then stops it and starts it again |
| `speakmux autostart on`, `off` | Starts it when you sign in, or no longer |
| `speakmux logs` | Shows the log of the gateway in the background |
| `speakmux serve` | Runs the gateway in this terminal, until Ctrl+C |
| `speakmux status` | Says whether it runs, where, and whether anything is wrong |
| `speakmux stop` | Stops it, also when it runs in another terminal |
| `speakmux web` | Opens its web page |
| `speakmux check-config` | Checks the settings file and prints what it will do. See [Checking a file](configuration.md#checking-a-file) |
| `speakmux admin reset-password` | Sets a new admin password for the web page, read from standard input |
| `speakmux help` | Lists the commands, or shows the help of one: `speakmux help stop` |


[install.md](install.md) says how to get the program. From a copy of the repository, write
`cargo run -p speakmux --` in place of `speakmux`. Install it before you use `start` on Windows: a program that
runs cannot be built again there, so a gateway started with `cargo run` stops the next build.

## Which settings file

Every command reads `config.toml` in the home folder of speakmux: `.speakmux` in your own folder, such
as `C:\Users\you\.speakmux` or `/home/you/.speakmux`. The store and the secrets file stand next to it.

- `--config <PATH>` names another file, for this one command. A relative path starts at the current
  folder.
- The variable `SPEAKMUX_HOME` names another home folder.

A `config.toml` in the current folder is not read on its own, because you use speakmux from any project,
and many projects have a file of that name. When there is one and the home folder has none, the message
says so.

A gateway and the commands that look for it must name the same file: after
`speakmux serve --config config.toml`, it is `speakmux status --config config.toml`.

## `speakmux setup`

Asks one question at a time, in a terminal, and does this:

1. Makes the settings file. When another program uses port 8080, the gateway gets the next free one.
2. Adds a provider, tests its key at no cost, and offers another one.
3. Offers to copy keys that the settings take from environment variables into `secrets.toml`, because a
   gateway in the background does not have your terminal's variables.
4. For the provider `local`, offers to download a model for each side that has none on this computer.
5. Makes the routes `default-stt` and `default-tts` from the models you choose, in your order. Your app
   names a route, so you can change the provider later without changing the app. `default-tts` speaks with
   the voice alias `default`, the first voice of each model; the web page changes it. A model of this
   computer is offered once it is downloaded.
6. Makes a key for your app, and takes a password for the web page.
7. Starts the gateway, and offers to start it each time you sign in.

It ends with the base URL, the models, the key and a few lines of Python. Run it again whenever you like:
it asks only for what is missing and takes nothing away.

For a script, `--yes` takes the suggested answers and asks nothing:

```bash
speakmux setup --yes --provider groq --key-env GROQ_API_KEY --app my-app
```

`--key-stdin` reads the key from standard input, `--no-start` leaves the gateway stopped, `--autostart`
starts it at each sign-in, and `--untested` saves a key that could not be tested. The password is then left
for later: `speakmux web` prints the link to choose one.

`speakmux` with nothing after it says whether it is set up and runs, and what to do next.

## `speakmux provider`

```bash
speakmux provider add                                # asks for everything
speakmux provider add groq                           # asks for the key only
speakmux provider add groq --key-env GROQ_API_KEY    # asks for nothing
```

`add` tests the key with a call that costs nothing, saves it in
[`secrets.toml`](configuration.md#the-secrets-file) and names it in the settings file, which it makes when
there is none. A key that the provider rejects is not saved. When the test cannot tell, as without a
network, it asks; `--untested` answers yes. For a provider that is there already, the key becomes another
key of it, and the gateway uses the next one when one has run out.

**A key is never an argument,** because other users of a computer can see those and a shell keeps them.
Type it when you are asked, which does not show it; pipe it with `--key-stdin`; or name a variable that has
it with `--key-env NAME`.

A server of your own needs its address and its models:

```bash
speakmux provider add openai_compatible --name server \
  --base-url http://127.0.0.1:8000/v1 --stt-model whisper-small
```

`--proxy NAME` is for a provider that can only be reached through a proxy: the key is tested through it, and
its calls go through it from then on. For another key of a provider that is there, only that key does.

- `list` shows each provider with its keys, by name and last four characters, and its models. It calls
  nothing. `--json` prints it for a script.
- `test` tests the keys again, of one provider or of all, and shows the models a key may use. The exit
  code is 1 when one does not work.
- `remove` asks first, or takes `--yes`. A provider that a route uses stays, and the route is named. The
  key stays in `secrets.toml`.
- `import-keys` is for settings with `env:NAME`. It copies each variable that the settings name from this
  terminal into `secrets.toml` and writes `secret:NAME` in its place, so that the gateway can run in the
  background. It copies all or none.

These commands work while the gateway runs, which then uses the change at once, and while it does not. A
settings file that you changed by hand and that the gateway does not use yet is never written over: run
`speakmux restart` first.

A command asks questions only in a terminal. In a script it names the missing option and ends.

## `speakmux provider passthrough` and `speakmux key passthrough`

```sh
speakmux provider passthrough deepgram speech     # its speech endpoints
speakmux provider passthrough deepgram all        # every address, with your key
speakmux provider passthrough deepgram off
speakmux key passthrough my-app on
```

An app reaches a provider's own API at `/passthrough/<provider>/` when both are on: the provider's, and its
own key's. `provider list` and `key list` show them. [pass-through.md](pass-through.md) explains what each
opens.

## `speakmux proxy`

```bash
speakmux proxy add office --url http://proxy.example:3128
speakmux proxy use office                      # every provider
speakmux proxy use direct --provider groq      # but not this one
speakmux proxy list
```

- `add` describes a proxy in the settings file. Nothing goes through it yet. With `--username`, it asks for
  the password and saves it in `secrets.toml`; `--password-stdin` and `--password-env NAME` are for scripts.
- `use` says what calls go through: a proxy, or `direct` for none, for every provider, for one with
  `--provider`, or for one key of it with `--key` too. `--reset` takes the choice back.
- `list` shows each proxy and what goes through it. `--json` prints it for a script.
- `remove` asks first, or takes `--yes`. A proxy that anything uses stays, and the command says what does.

[proxies.md](proxies.md) explains which choice wins, what a proxy can see and what to check when one fails.

## `speakmux metrics`

```bash
speakmux metrics on           # /metrics answers programs on this computer
speakmux metrics key          # and other computers, with this key
speakmux metrics status
speakmux metrics off
```

Numbers about requests, errors, delays and cost for a monitoring tool of your own, such as Prometheus and
Grafana. They are off until you turn them on, and nothing goes to anyone else. [monitoring.md](monitoring.md)
says how to connect a tool.

- `key` makes a key, shows it once and keeps it in `secrets.toml`. From then on every reader needs it. Made
  again, the new key takes the place of the last one; `key --remove` takes it back.
- `status` says who may read them and where they are sent. With `--json` it prints that for a script.
- Where they are sent over OpenTelemetry is written in the settings file:
  [`[metrics.otlp]`](configuration.md#metricsotlp).

## `speakmux telemetry`

```bash
speakmux telemetry show       # everything a report would say, and the last one that was sent
speakmux telemetry on
speakmux telemetry off
```

One small report a week tells the speakmux project that a gateway is in use and about how much. It is off unless
you turn it on. [telemetry.md](telemetry.md) explains each field. With `--json`, `show` prints it for a script.

## `speakmux model`: models on this computer

speakmux can turn speech into text and text into speech on your own computer, with no provider and no
network. It needs a model, which you download once, and the provider `local`, which needs no key.
[This computer](providers/local.md) says what each model is
good at, how long it takes and what a request may ask.

```bash
speakmux provider add local
speakmux model get omnilingual-1b
speakmux transcribe recording.wav --model local/omnilingual-1b
speakmux model get supertonic-3
speakmux say "Good morning" --out morning.wav --model local/supertonic-3 --voice female-1
speakmux model list
speakmux model remove omnilingual-1b
```

| Model | Good for | Download | On the disk | Licence |
| --- | --- | --- | --- | --- |
| `whisper-turbo` | Speech to text in about 100 languages, with punctuation. English and Hindi were tried and are good; Gujarati is not usable | 564 MB | 1,037 MB | MIT |
| `omnilingual-1b` | Speech to text in more than 1,600 languages by its makers' account. Hindi and Gujarati were tried and are the best here. No punctuation, and English names are misspelt | 788 MB | 1,033 MB | Apache-2.0 |
| `parakeet-v3` | Quick speech to text in 25 languages of Europe, with punctuation. English was tried and is good. No Hindi or Gujarati | 488 MB | 672 MB | CC-BY-4.0 |
| `whisper-base` | Speech to text on a slow computer, English only | 208 MB | 161 MB | MIT |
| `omnilingual-300m` | As `omnilingual-1b`, on a slow computer, with more slips | 293 MB | 366 MB | Apache-2.0 |
| `supertonic-3` | Text to speech in 31 languages, ten voices. English and Hindi were tried | 129 MB | 146 MB | OpenRAIL-M |
| `paradee-1.3` | Tiny and quick text to speech in English, Hindi, French and Spanish, eight voices. English was tried and is good; Hindi can be understood, with some sounds blurred | 11 MB | 11 MB | Apache-2.0 |

A megabyte is a million bytes here. **Services** on the web page has the same list, with **Download** and
**Remove**, once the service "This computer" is added.

- `get` shows the size, the free room and the licence, and downloads only after your yes. `--yes` agrees to
  the licence for a script. Without a name it asks which model. While the gateway runs, the gateway downloads
  it and goes on when you close the terminal; otherwise the command does, and the gateway can be started when
  it is done.
- A download that broke off goes on where it stopped when you run the command again. Two are never made at
  once: the second one waits.
- **OpenRAIL-M** lets you use Supertonic, also to earn money, but not for a list of purposes, such as medical
  advice or passing as a real person, and whoever hears its speech must be told that a machine made it. Read
  its text before you agree.
- `remove` deletes a model, or stops its download and deletes what came of it.
- A download goes through the proxy that `[network]` names; see [proxies.md](proxies.md).
- The models are in the folder `models` next to the settings file; [`models_dir`](configuration.md#local)
  names another one, for example on a larger disk.
- They come from the release pages of [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx/releases), the
  library that runs them, and Paradee from its makers' pages on [Hugging
  Face](https://huggingface.co/sahilmahendrakar/Paradee-8M-v1.3) and
  [GitHub](https://github.com/sahilmahendrakar/paradee). speakmux knows the size and the SHA-256 of each file and keeps no other.
- The `lite` downloads have no local speech, and neither has a program built from source without
  `--features local-speech` ([install.md](install.md#build-it-from-source)). In them `list` works and `get` says so.

## `speakmux voice`: cloned voices

```bash
speakmux voice clone Asha --file asha.wav
speakmux say "Good morning" --out morning.wav --model gnani/vachana-vc-v1 --voice Asha
```

- `clone` makes a voice from a recording of one person. It asks whether that person agreed, and sends nothing
  without a yes; `--speaker-agreed` says so in a script. It needs the gateway to run and a provider that makes
  voices, which today is [Gnani](providers/gnani.md#cloned-voices): WAV or MP3, 5 to 30 seconds. With more than
  one such provider, `--service` names it.
- `list` shows the voices and the model that speaks with each, and takes `--json`.
- `delete` takes one away: a request that names it is refused from the next one on.

## `speakmux key`

`speakmux key create my-app` makes a key for an app and prints it once, with the base URL to use.
`speakmux key list` shows the names, the last four characters and when each was last used, and
`speakmux key remove my-app` takes one away: the app is refused from the next request on. They are the
[access keys](dashboard.md) of the web page.

## Trying it: `models`, `voices`, `say`, `transcribe` and `usage`

```bash
speakmux say "Good morning" --out morning.wav
speakmux transcribe morning.wav
```

- `models` lists the routes and every `provider/model`, for each side. `voices` lists the voices of
  `default-tts`, or of the model you name after it. Neither costs anything, and both take `--json`.
- `say` writes speech to the file after `--out`. The end of its name is the format: `wav`, `mp3`, `flac`,
  `ogg`, `opus`, `webm`, `m4a` or `pcm`, of which a provider may have only some. `-` in place of the text
  reads it from standard input.
- `transcribe` prints the text on standard output, so `> meeting.txt` saves it.
- Both use the routes `default-tts` and `default-stt` unless you name another with `--model`, and take
  `--language`; `say` takes `--voice`. Both are **paid calls** and need the gateway to run. They say who
  answered, in what time and at about what cost, and the usage log counts them with the web page's own
  Speak and Listen.
- `usage` shows requests, failures and cost for each model, for the last 30 days or `--days N`. The cost is
  what a provider billed where that is known, and an estimate elsewhere.

## `speakmux start`

Starts the gateway in the background and waits until it answers. You can close the terminal. It checks the
settings first and prints every problem as `serve` does, with exit code 1. While no admin password is set,
it prints a link to choose one.

**Keys must be in `secrets.toml`.** A gateway in the background does not have the environment variables of
your terminal, so settings with `env:NAME` are refused, and the message lists the names.
`speakmux provider import-keys` copies them.

| | Windows | macOS | Linux with systemd | Linux without it |
| --- | --- | --- | --- | --- |
| It runs as | A hidden process of yours | A launchd agent of yours | A systemd user service of yours | A process of yours |
| After a crash | It stays stopped | It is started again | It is started again | It stays stopped |
| When you sign out | It ends | It ends | It ends, unless lingering is on | It goes on, as a rule |
| At sign-in | Offered | Offered | Offered | Not offered |

None of them needs an administrator.

On a Linux server, services of a user end when the user signs out. `loginctl enable-linger` keeps them
running, and starts the enabled ones with the computer. speakmux names the command where it matters and
does not run it.

`SPEAKMUX_SERVICE=none` keeps speakmux away from systemd and launchd: `start` then makes a plain process.
In a container, use `speakmux serve`.

For a service of the whole computer, write a systemd unit of your own that runs `speakmux serve --config
/etc/speakmux/config.toml` as a user of its own. `SIGTERM` stops it in order, and an `EnvironmentFile`
gives it variables for `env:NAME`.

## `speakmux restart`

For a change made by hand to the settings, or a new version of speakmux. A mistake in the settings is
printed and the running gateway is left alone. So is one that runs in a terminal with `serve`. When none
runs, it is started.

## `speakmux autostart on` and `off`

`on` starts the gateway each time you sign in; `off` ends that. Neither starts or stops one now. `status`
says which it is. Each `start` writes the path of the program again, so after you have moved speakmux, run
`start` once.

On Linux with systemd, `start` and `on` write a service file in `~/.config/systemd/user`, which `stop` leaves
there for the next start. `off` deletes it, unless the gateway runs: systemd needs the file to start it again
after a crash. So `speakmux stop` and then `speakmux autostart off` leave nothing behind.

On Windows it is an entry in your own list of startup apps, which Task Manager shows too. A second program
next to `speakmux.exe`, `speakmuxw.exe`, starts the gateway there without a window. `cargo install` puts
both in place.

## `speakmux logs`

Prints the last 100 lines; `--lines N` prints another number, and `--follow` goes on until Ctrl+C. The log
has a line for each request and every warning, and no key and no setup link.

There is a file for each day, by the date in UTC, in the folder `logs` next to the settings file, such as
`logs/config.toml.2026-12-24.log`. The last 7 are kept. `serve` logs in its own terminal instead.

## `speakmux status`

```text
speakmux is running at http://127.0.0.1:8080
  Base URL   http://127.0.0.1:8080/v1
  Web page   http://127.0.0.1:8080/
  Running    for 2 h 5 min in the background, version 0.1.0, process 11589
  Providers  deepgram, groq
  Routes     2
  Settings   /home/you/.speakmux/config.toml
  Sign-in    does not start when you sign in
```

Below that comes a line for everything that waits for you: a problem in the settings file, a change made
by hand and not loaded yet, a key without a value, or a gateway older than the command. It calls no
provider. `--json` prints the same for a script.

| Exit code | Meaning |
| --- | --- |
| 0 | It runs, or is starting |
| 3 | It does not run. When the last one crashed, was cut off or could not start, `status` says so |
| 1 | That could not be found out |

## `speakmux stop`

The gateway takes no new connection, finishes the requests in progress within
[`shutdown_grace_ms`](configuration.md#server) and ends. The command waits until it has. `--force` ends
it at once and cuts those requests off. When nothing runs it says so, with exit code 0.

Ctrl+C in the terminal of `serve` and the signal `SIGTERM`, which `docker stop` and
`systemctl stop` send, stop it in the same order. A second signal ends it at once.

## `speakmux web`

Opens the page in your browser; `--print` only prints the address. While no admin password is set, it
prints a link to choose one and opens nothing. The link works once, for an hour, and any link given
before it stops working.

## How the commands find the gateway

These files stand next to the settings file while the gateway runs, here for `config.toml`:

- `config.toml.lock`, which the gateway holds locked. The operating system lets go of the lock when the
  process ends, however it ends. The file stays behind, empty.
- `config.toml.run.json`, with the address, the process and a key made for this run. On Linux and macOS
  only you can read it. On Windows it has the access of its folder, as the secrets file has, so keep the
  settings in your own folder. An orderly stop removes it.
- `config.toml.failed.txt`, only after a gateway in the background could not start, with the reason.

A second gateway with the same settings file is refused. The key opens the admin API from this computer
only, and nothing under `/v1`. Whoever can read it can read the secrets file next to it too, so do not
share the folder. When nothing can be written there, as in a read-only mount of a container, `serve` says
so and runs without the two files, and the other commands do not find it.
[Decision record 0015](adr/0015-commands-and-the-running-gateway.md) gives the reasons.
