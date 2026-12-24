# speakmux Stage 6e (Command Line and Background Running) Implementation Plan

Status: accepted, 2026-12-24. The owner took every suggested answer and asked for two things more: the
command that opens the web page is `speakmux web`, and every command has help (Decision 11). Part 1 is
built; "Outcome" at the end says what differs.

**Goal:** someone installs speakmux, answers a few questions in a terminal, and from then on it runs in
the background while they work on their own project. Later they start, stop and check it, and add or
change providers, with short commands. The web page and the commands change the same settings and never
overwrite each other.

```text
speakmux setup           # once: providers, keys, a key for your app
speakmux start           # runs in the background; the terminal can be closed
speakmux status          # is it running, where, and is anything wrong
speakmux web             # opens the web page
speakmux provider add    # asks which provider, takes the key hidden, tests it
speakmux stop
```

**Architecture:** the gateway stays one program, `speakmux serve`. The new commands start that same
program in the background with what each system offers for it. A running gateway leaves a small private
file next to its settings that says where it listens and holds a key made for that run. The commands use
it to call the admin API that the web page already uses, so there is one place where settings change.
While the gateway is stopped, the commands make the same change with the same code on the files.

**Tech stack:** Rust, `clap` (in use), `reqwest` (in use) for the calls to the running gateway,
`std::fs::File::try_lock` (Rust 1.89 and later). Three new packages: `rpassword` (hidden input),
`tracing-appender` (daily log files) and, on Windows only, `windows-registry` (Microsoft's; part 2 took
`winsafe` instead, see the end). `cargo-deny`
checks their licences in CI. No `unsafe`, as the workspace forbids it.

**Spec:** `docs/design.md` sections 5, 5.4 and 9; decision record 0009; and a new decision record that
Part 1 writes from "Decisions" below, with the next free number (0012 and 0013 are taken).

**Depends on:** main at `f91391f`. No store migration is needed.

## What there is today

Read on main at `f91391f`, 2026-12-24.

- **Three commands:** `check-config`, `serve` and `admin reset-password`. `serve` holds the terminal
  until Ctrl+C.
- **No background running** on any system, and no command that asks a running gateway anything.
- **Only Ctrl+C stops it in order.** `docs/configuration.md` says it: `SIGTERM`, which `systemctl stop`
  and `docker stop` send, cuts off requests in progress. That has to change before anything can run it
  in the background on Linux or macOS.
- **The settings file is `config.toml` in the current folder.** That suits one checkout, and not a
  command typed from any project's folder.
- **The log goes to standard error only.** So does the setup link for the web page, which is a secret
  for an hour.
- **The hard part exists.** The admin API adds and removes providers, tests a key for free, saves with a
  version check, keeps ten backups and applies a change without a restart. `ConfigFiles`, `SecretsFile`
  and `edit::apply` in `speakmux-core` do the file work.
- **A route cannot be created** by the page or the API: only a hand edit makes a `[chains.NAME]`.
- **An empty settings file is valid.** With no provider and no gateway key the gateway starts, and keys
  for apps come from the store.
- `docs/design.md` planned a `models` command, which is not built.

## How others do it

From their own documentation, read on 2026-12-24. The pages were read as copies, some weeks old.

| | Ollama | OpenClaw | Hermes Agent (Nous Research) |
| --- | --- | --- | --- |
| First setup | An installer; then `ollama` and its prompts | `openclaw onboard`: a guided setup that ends with the background service and a health check | `hermes setup`: a guided setup, or one section of it |
| Providers | Models: `pull`, `ls`, `rm` | In the guided setup | `hermes model` (guided) and `hermes auth` (add, list, remove) |
| Start and stop | The app or the system's service. No command stops the server or tells whether it runs | `openclaw gateway install`, `start`, `stop`, `restart`, `status`, `uninstall` | `hermes gateway` with the same six |
| Windows | The installer needs no administrator; runs in the background | A scheduled task; if that is denied, the Startup folder | A scheduled task at sign-in, with one administrator prompt; otherwise the Startup folder |
| macOS | An app | A LaunchAgent | launchd |
| Linux | A system service with a user of its own | A systemd user service | systemd |
| Settings | Environment variables | `~/.openclaw` | `~/.hermes`, keys in `.env`; `%LOCALAPPDATA%\hermes` on Windows |
| Logs | Files in `%LOCALAPPDATA%\Ollama`; `journalctl` on Linux | Not looked up | `hermes logs` |

Three lessons:

- All three pair a guided setup with plain commands, and need no full-screen interface to run the
  service.
- OpenClaw and Hermes both need a second way on Windows, because creating a scheduled task can be
  denied. Microsoft's page says that only administrators can schedule tasks.
- Hermes takes a key as an argument (`--api-key sk-...`). That leaves the key in the shell's history, so
  speakmux will not.

## Decisions

### 1. What "CLI window" means **(owner)**

- **Suggested: plain commands with a guided setup.** `speakmux setup` and `speakmux provider add` ask
  questions one at a time. `speakmux` alone shows whether it runs and the commands to use next. It works
  in every terminal, over SSH and in scripts, and the web page stays the place for charts and routes.
- Or: a full-screen interface in the terminal, with panels and arrow keys. It would repeat much of the
  web page, needs its own tests on three systems, and could still be added on top of these commands.

### 2. When it is built **(owner)**

- **Suggested: now, as stage 6e,** beside streaming and before the other cloud providers. It hardly
  touches the files that streaming and OpenAI's daily costs change, and every later provider is then
  set up by the same command.
- Or: in milestone 9, with the release. Nobody can install speakmux without its source before then.

### 3. How it runs in the background on Windows **(owner)**

- **Suggested: a hidden process of the signed-in user, with no administrator prompt.** `speakmux start`
  starts it with no window. Starting at sign-in is one entry in the user's own `Run` list in the
  registry. It stops when the user signs out, and Windows does not start it again after a crash;
  `status` then says that it ended unexpectedly.
- Or: a scheduled task, as OpenClaw and Hermes do. It can start again after a failure, but creating it
  may be refused without an administrator, so the first way is needed as well.
- Or: a real Windows service. It runs before anyone signs in, which suits a server, but it needs an
  administrator, runs as another user and cannot see the user's own folder. It could follow later.

On macOS it is a LaunchAgent, and on Linux a systemd user service. Both start the gateway again after a
crash.

### 4. Starting at sign-in **(owner)**

- **Suggested: off until the person says yes.** `setup` asks once, and `speakmux autostart on` and
  `off` change it.
- Or: on as soon as `start` is used, as Ollama's service on Linux does.

### 5. One home folder **(owner)**

- **Suggested:** `.speakmux` in the user's home folder holds `config.toml`, `secrets.toml`, the store,
  the backups and the logs, on every system. `SPEAKMUX_HOME` moves it. Every command uses it unless
  `--config` names another file, and that includes `serve`, `check-config` and `admin reset-password`,
  which read `config.toml` in the current folder today. Many projects have a `config.toml` of their own,
  and a command typed there must not pick it up. When the home folder has no settings but the current
  folder has a `config.toml`, the message says to add `--config config.toml`.
- Or: keep the current folder for the three commands of today and use the home folder for new ones
  only. Nothing changes for existing checkouts, but `serve` and `start` would read different files.

### 6. How a command proves it may change a running gateway **(owner)**

- **Suggested: a key for each run, in a file only the user can read.** Whoever can read that file can
  already read `secrets.toml` beside it, so it gives away nothing new, and no password is asked for. See
  "The local key".
- Or: ask for the admin password each time. It protects against someone at an unlocked computer, but
  scripts then need the password, and that person could reset it with `admin reset-password` anyway.

### 7. Keys that only a terminal knows **(owner)**

A background gateway does not see the variables a terminal has set, so a file with `env:GROQ_API_KEY`
works with `serve` and fails when it starts at sign-in.

- **Suggested:** keys entered with the commands go to `secrets.toml`, as those of the web page do. When
  the settings name variables, `start` lists them and refuses, and `speakmux provider import-keys`
  copies them from this terminal into `secrets.toml` and changes `env:NAME` to `secret:NAME`, after
  showing the names and asking. A backup is kept.
- Or: pass this terminal's variables on at each `start`. It needs no change of the file, but starting
  at sign-in would then fail, or behave differently from `start`.

### 8. A first route for each side **(owner)**

- **Suggested:** `setup` offers to make two routes from the providers added, `default-stt` and
  `default-tts`, in the order the person gives. The app then names a route, so changing the provider
  later needs no change in the app, and a second provider gives a fallback at once. This adds one change,
  "add a route", to the core and the admin API; the page can use it later.
- Or: no route. The app names `groq/whisper-large-v3-turbo` and the like, and routes stay a hand edit.

### 9. Which other commands come first **(owner)**

- **Suggested:** the table in "The commands". Beyond running and providers: `key` for app keys, `web`
  for the web page, `models`, `voices`, `say`, `transcribe`, `usage` and `logs`.
- Or: only running, setup and providers (Parts 1 to 4), and the rest when someone asks.

### 10. Smaller choices, decided here

- **Words.** The commands say "provider", as the settings file does. The page says "service", which here
  would be confused with the background service.
- **A key is never an argument.** It is typed hidden, or piped with `--key-stdin`, or named with
  `--key-env NAME`. It is never printed; lists show its name and last four characters, as the page does.
- **Every question has a flag,** so scripts can do all of it. Without a terminal a command never waits
  for an answer: it stops and names the missing flag.
- **Menus are numbered lists.** They work in any terminal and with a screen reader.
- **`--json`** on `status`, `provider list`, `key list`, `models`, `voices` and `usage`.
- **Exit codes:** 0 done, 1 failed, 2 wrong use, and for `status` 3 when it is not running, as
  `systemctl` does.
- **`start` waits** until the gateway answers `/health` or has ended, and prints the same problems as
  `serve`. A second `start` says that it already runs, and where.
- **`restart` checks the settings first** and leaves the running gateway alone when they have a problem.
- **Logs:** in the background the gateway writes one file a day in `logs/` and keeps seven. `serve` in a
  terminal prints, as today. The setup link never goes to a log file: `speakmux web` shows a new one.
- **`speakmux update`** waits for milestone 9, because there is no release to fetch. `status` already
  says when the running gateway is older than the command, so `restart` is not forgotten.
- **A sample of code at the end of `setup`:** the base URL, the model name and a few lines with the
  OpenAI SDK, with the key's place marked and not filled in.

### 11. Help at every level (asked for by the owner)

- `speakmux help`, `speakmux provider help`, `speakmux provider add --help` and
  `speakmux provider add help` all show the help of the command they name. The one exception is
  `speakmux say help`, which speaks the word.
- Each help says what the command does and ends with examples to copy.
- A wrong or unfinished command says what is wrong, then shows the help of the level it got to, on
  standard error, with exit code 2. A misspelt command is met with the nearest one.
- A test walks every command and fails for one with no help or no example, so a later command cannot
  come without them.

### Not in this plan

- Removing a key's value from `secrets.toml`. The page leaves it there too; both should change together.
- Changing routes, voices and prices by command. The page and the file do that.
- A tray icon, an installer, Homebrew, winget and the Docker image: milestone 9. In a container, `serve`
  stays the right command.
- Managing a gateway on another computer.
- A service for all users of a computer. `docs/configuration.md` gains a sample systemd unit for that.

## The commands

| Command | What it does | Calls a provider |
| --- | --- | --- |
| `speakmux` | Says whether it runs and what to do next | No |
| `speakmux setup` | Guided first setup. Safe to run again: it offers what is missing and wipes nothing | Free key tests |
| `speakmux start`, `stop`, `restart` | The background gateway. `stop` lets requests finish; `stop --force` does not | At start: the voice lists, as `serve` does |
| `speakmux status` | Running or not, address, version, since when, start at sign-in, providers, and problems | No |
| `speakmux logs` | The last 100 lines; `--follow` goes on; `--lines N` | No |
| `speakmux autostart on`, `off` | Start at sign-in | No |
| `speakmux provider add [KIND]` | Asks for the kind, takes the key, tests it, saves it | A free key test |
| `speakmux provider list` | Providers, their keys by name and the last test | No |
| `speakmux provider test [NAME]` | Tests the keys again and shows the models they can use | A free key test |
| `speakmux provider remove NAME` | Removes it after a question; refuses while a route uses it and names the route | No |
| `speakmux provider import-keys` | Decision 7 | No |
| `speakmux key create NAME`, `list`, `remove NAME` | Keys for apps. A new key is shown once | No |
| `speakmux web` | Opens the web page; before a password is set, with a new setup link. `--print` only prints the address | No |
| `speakmux help`, or `help` after any command | Decision 11 | No |
| `speakmux models`, `voices [MODEL]` | What an app can name | No |
| `speakmux say TEXT --out FILE` | Speaks a text to a file, and shows who answered, the time and the cost | **Yes, a paid call** |
| `speakmux transcribe FILE` | Turns a clip into text, with the same details | **Yes, a paid call** |
| `speakmux usage [--days N]` | Requests and cost by provider | No |
| `speakmux serve`, `check-config`, `admin reset-password` | As today, with the home folder of Decision 5 | `serve`, as today |

A first setup:

```text
$ speakmux setup
Settings go in C:\Users\you\.speakmux

Which provider do you want to add?
  1  Deepgram        speech to text, text to speech
  2  Gemini          speech to text, text to speech
  3  Gnani           speech to text, text to speech
  4  Groq            speech to text, text to speech
  5  OpenAI          speech to text
  6  Another server that speaks OpenAI's format
Number: 4
Groq API key (hidden):
Testing the key, which costs nothing... it works.
Add another provider? [y/N] n

Make the routes default-stt and default-tts, so your app needs no change
when you switch provider? [Y/n]
Name of the app that will use speakmux: my-project
Its key, shown only now:  smx_...
Choose a password for the web page, or press Enter to do it later:
Start speakmux now? [Y/n]
Start it each time you sign in to this computer? [y/N]

speakmux is running at http://127.0.0.1:8080
  Base URL   http://127.0.0.1:8080/v1
  Models     default-stt, default-tts
```

## How it works

### Is it running?

- The gateway holds a lock on `speakmux.lock` beside its settings for as long as it runs, `serve` in a
  terminal included. The system lets go of the lock when the process ends, however it ends. A command
  asks for the lock: refused means running. No process number is ever trusted on its own, so an old
  number that now belongs to another program can do no harm.
- Beside it, `run.json` holds the process number, the address, the version, the start time and the local
  key. An orderly stop removes it. A `run.json` with no lock means that the gateway ended unexpectedly,
  and `status` says so and points to the log.
- They are two files because Windows may stop others from reading a locked file.
- When the folder cannot be written (a read-only mount in a container), `serve` logs one line and runs
  without them, as today.

### The local key

- 256 random bits made at each start. The gateway keeps only the hash, compares in constant time, and
  never logs the key. `run.json` is written as `secrets.toml` is: mode `0600` on Unix, and in the user's
  own folder on Windows.
- It is accepted as `Authorization: Bearer` on `/admin/api/` only, never on `/v1/`, and only from this
  computer, even when `allow_remote` is on.
- A request with it needs no session and no `X-Speakmux-Request`: those stop another site's page from
  using the browser's cookie, and a web page cannot know this key. A wrong key is refused and never falls
  back to the cookie.
- The commands never send it through a proxy, even when the environment names one.
- When `listen` names one network address, a command's own connection comes from that address and not
  from `127.0.0.1`. The check counts it as this computer when the peer is the address the gateway
  listens on.

### Changing settings

1. The command looks at the lock.
2. **Running:** it reads the version of the settings and sends the change to
   `POST /admin/api/config/changes`, as the page does. The gateway checks, saves, backs up and applies it
   without a restart. If the page saved something in between, the answer is `config_changed`; the command
   reads again and tries once more, and then stops and says so.
3. **Stopped:** the command takes the lock itself, so no gateway starts meanwhile, and does the same with
   the code the server uses, which moves out of the HTTP handler into a function both call. The key test
   is the registry's own.
4. **The file was edited by hand and not reloaded:** refused, with `speakmux restart` as the way on. A
   hand edit is never overwritten, as today.

App keys work the same way: through the admin API while it runs, so that the new key counts at once, and
in the store while it is stopped.

### Start and stop on each system

| | Windows | macOS | Linux with systemd | Linux without it |
| --- | --- | --- | --- | --- |
| Start | A new process with no window (`CREATE_NO_WINDOW`), in a process group of its own | `launchctl bootstrap` of an agent | `systemctl --user start` | A new process in a group of its own that ignores the terminal's closing |
| At sign-in | `HKCU\...\Run` | The agent's file in `~/Library/LaunchAgents` | `systemctl --user enable` | Not offered; the message says why |
| After a crash | Stays stopped | Started again | Started again | Stays stopped |
| Without anyone signed in | No | No | With `loginctl enable-linger`, which `autostart on` explains and does not run | No |

- **Stop is the same everywhere:** the command calls a new `POST /admin/api/stop`. The gateway takes no
  new connection, finishes requests within `shutdown_grace_ms` and ends with code 0, so systemd and
  launchd do not start it again. The command waits for the lock to be free. If it is not free a few
  seconds after the grace time, it says so and names `stop --force`.
- **`SIGTERM` stops in order too,** in `serve` as well. This also mends `docker stop`.
- **At sign-in on Windows** a console program would flash a window. A second, tiny program,
  `speakmuxw.exe`, has no console and only starts the gateway, as Python has `pythonw.exe`. The other way,
  a VBScript file, is what Hermes uses in the Startup folder, and Microsoft is retiring VBScript.
- **macOS allows a process 256 open files** by default, below `max_connections`. The agent's file raises
  it.
- The path of the program is written into the agent, the unit and the `Run` entry. After speakmux has
  moved, `start` notices that they name another program and writes them again.

## Hard cases

1. `start` twice at the same moment: one gets the lock, and the other says that it already runs.
2. The port is taken: `start` ends with the message `serve` gives. `setup` offers the next free port
   before it saves.
3. The computer loses power: the lock is gone, `run.json` is left, and `start` works.
4. The page is saving while `provider add` runs: neither change is lost.
5. A key has a space or a line end from copying: trimmed. An empty key is refused before any test.
6. The key test cannot reach the provider: the command says that it could not tell and asks whether to
   save. With flags only, it does not save unless `--untested` is given.
7. `provider remove` on one that a route uses: refused, and the route named. It never breaks a route.
8. Settings with a mistake after a hand edit: `status` and `stop` still work, because they need only
   `run.json`.
9. A home folder with spaces or with letters outside English, on each system.
10. The command is newer than the running gateway and asks for something it does not have: the message
    says to run `speakmux restart`.
11. `speakmux start` through `cargo run` on Windows: the built `speakmux.exe` is in use while it runs, so
    the next build fails. The docs say to install a copy with `cargo install --path crates/speakmux`.
12. A gateway started by `serve` in a terminal: `status` and `stop` work on it. `restart` refuses, since
    it would move it to the background.

## Parts

Each part is one pull request that leaves main working, with its docs, changelog and tests. Pushing,
opening and merging wait for the owner, as in the other stages.

| Part | Branch | What it adds |
| --- | --- | --- |
| 1 | `command-line-status-and-stop` | The home folder, the lock and `run.json`, the local key, `POST /admin/api/stop`, `SIGTERM`, `status`, `stop`, `web`, help at every level, the decision record |
| 2 | `command-line-background` | `start`, `restart`, `logs`, `autostart` on the three systems, daily log files |
| 3 | `command-line-providers` | `provider` and `key`, the shared code for changes, `import-keys` |
| 4 | `command-line-setup` | `setup`, `speakmux` alone, the "add a route" change, the README's quick start rewritten around it |
| 5 | `command-line-tools` | `models`, `voices`, `say`, `transcribe`, `usage` |

This plan is on `command-line-and-background-service-8xdv8g`.

**Order with other work:**

- The streaming branches and `openai-daily-costs`, as pushed on 2026-12-24, do not change `crates/speakmux` (the program with the
  commands), so the only shared files are the changelog, the design document, the configuration page and
  the server's list of admin routes. Whoever merges second settles those.
- The security fix for the admin sign-in limit and the proxy guard is not on main yet. It changes the
  check that Part 1 extends (`admin/guard.rs`). Part 1 is best built after it is merged. If it is not by
  then, Part 1 goes first and the fix must keep the local key's rules: this computer only, `/admin/api/`
  only.
- `say` streams once the streaming parts are on main. Until then it writes the whole file.

## Tests

- **In CI, on all five machines** (three systems): start as a plain process, `status`, change a provider
  while running and while stopped, `stop`, a forced stop, a crash, two starts at once, an address in use.
  Providers are the fake ones the tests use today, so no key is needed.
- **The admin check:** the local key from this computer, from another one, on `/v1/`, wrong, old, with
  `allow_remote`, and that a web page cannot use it.
- **No key in any output:** a test searches everything the commands print and log for the keys it used.
- **The agent, the unit and the `Run` entry** are compared with stored texts on every system. Whether
  CI's machines allow a real systemd user service and a real agent is to be tried (verify).
- **On the owner's Windows PC, after Part 2:** start, close the terminal, use it from a project, sign out
  and in, stop. About ten minutes, with no paid call. After Part 4: one `setup` from nothing.

## To verify while building

- That a `Run` entry and `speakmuxw.exe` show no window on Windows 11.
- That a gateway started from Windows Terminal, VS Code's terminal and `cargo run` outlives each of them.
- How long systemd and launchd wait after `SIGTERM` before they kill, against `shutdown_grace_ms`.
- Whether a user may run `loginctl enable-linger` for themselves without `sudo` on Ubuntu and Fedora.
- macOS on a real Mac. Nobody has said that one is at hand; CI covers the plain process only.

## Outcome: what differs from the plan

Part 1:

- The lock and the note are named after the settings file, `config.toml.lock` and
  `config.toml.run.json`, not `speakmux.lock` and `run.json`: `scripts/e2e` keeps several settings files in
  one folder, and each is a gateway of its own.
- The gateway writes its note twice: when it has the lock, so that a crash's old process number is gone at
  once, and when it can answer.
- `web` opens nothing while no password is set. It prints the link, because the link holds a code and
  other users of a computer can read what a program is started with.
- The two endpoints for commands, `stop` and `setup-link`, are not in the page's OpenAPI description.
- The decision record is 0015. 0014 is kept for live transcription.
- A signal while the gateway still starts ends it at once: nothing is in progress yet.

Part 2:

- One Windows crate, `winsafe`, in place of `windows-registry`. The standard library hands every handle of
  a command to the programs it starts, so a script that reads the output of `speakmux start` would wait
  until the gateway ends. `winsafe` starts a program without them, and also writes the `Run` entry.
- A gateway in the background that cannot start writes why to `config.toml.failed.txt`, because nobody sees
  what it prints. `start` prints it, and `status` too.
- launchd starts whatever is in `~/Library/LaunchAgents` at sign-in, so the agent is in that folder only
  while `autostart` is on, and next to the settings otherwise.
- Settings files other than the one in your own `.speakmux` have a service of their own, named after a
  hash of the path.
- `SPEAKMUX_SERVICE=none` was added for the tests, and for a systemd that is there and does not work.
- A systemd user session was made in a Linux container, and start, crash, sign-in, stop and a taken port
  were tried in it. Windows and macOS are run by CI only.

Part 3:

- While no gateway runs, a command runs the admin API inside itself, without a network, and calls it as it
  would call a gateway. So no code moved out of the HTTP handlers, and both ways pass the same checks. It
  holds the gateway's lock meanwhile, and asks no provider for its voices.
- `import-keys` is one new change of the admin API, `import_key`, because the keys of `[server.auth]` and
  `[billing.openai]` could not be changed by the ones there were.
- `provider add` for a provider that is there adds another key to it.

Part 4:

- `default-tts` gets a voice, which the plan had not thought of: a voice alias `default` with the first voice
  of each model, because each provider has voices of its own and OpenAI's SDK always sends one.
- The next free port is taken without a question, and named.
- `setup --yes` was added for scripts, and leaves the password for later.

Part 5:

- `say` and `transcribe` need a gateway that runs, so that the usage log counts them. The other three work
  while none does.

## Pages

| Product | Pages |
| --- | --- |
| Ollama | https://docs.ollama.com/cli, https://docs.ollama.com/quickstart, https://docs.ollama.com/windows, https://docs.ollama.com/linux (copies of 2026-10-26 and 27) |
| OpenClaw | https://docs.openclaw.ai/cli/gateway/service, https://docs.openclaw.ai/platforms, https://docs.openclaw.ai/start/wizard-cli-reference (2026-12-23) |
| Hermes Agent | https://hermes-agent.nousresearch.com/docs/user-guide/windows-native (2026-12-23), https://hermes-agent.nousresearch.com/docs/getting-started/quickstart (2026-12-24), https://hermes-agent.nousresearch.com/docs/reference/cli-commands; all three now lead to hermesagent.com |
| Microsoft | https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/schtasks-create, https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys, https://learn.microsoft.com/en-us/windows/win32/procthread/process-creation-flags, https://learn.microsoft.com/en-us/windows/whats-new/deprecated-features |
| Apple | https://developer.apple.com/library/archive/documentation/MacOSX/Conceptual/BPSystemStartup/Chapters/CreatinglaunchdJobs.html |
| Rust | https://doc.rust-lang.org/std/fs/struct.File.html |
