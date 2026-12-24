# The commands

`speakmux` is one program: it is the gateway, and it holds the commands that look after it. Every
command has help with examples: `speakmux help`, `speakmux status --help` and `speakmux status help`
all work. After a command that is wrong or unfinished, the help of that command follows the problem.

| Command | What it does |
| --- | --- |
| `speakmux serve` | Runs the gateway in this terminal, until Ctrl+C |
| `speakmux status` | Says whether it runs, where, and whether anything is wrong |
| `speakmux stop` | Stops it, also when it runs in another terminal |
| `speakmux web` | Opens its web page |
| `speakmux check-config` | Checks the settings file and prints what it will do. See [Checking a file](configuration.md#checking-a-file) |
| `speakmux admin reset-password` | Sets a new admin password for the web page, read from standard input |
| `speakmux help` | Lists the commands, or shows the help of one: `speakmux help stop` |

Running in the background, starting at sign-in, and adding providers from the terminal are planned:
see the [plan](plans/2026-12-24-m6e-command-line.md).

From a copy of the repository, write `cargo run -p speakmux --` in place of `speakmux`, or install the
program once with `cargo install --path crates/speakmux --locked`.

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

## `speakmux status`

```text
speakmux is running at http://127.0.0.1:8080
  Base URL   http://127.0.0.1:8080/v1
  Web page   http://127.0.0.1:8080/
  Running    for 2 h 5 min, version 0.0.0, process 11589
  Providers  deepgram, groq
  Routes     2
  Settings   /home/you/.speakmux/config.toml
```

Below that comes a line for everything that waits for you: a problem in the settings file, a change made
by hand and not loaded yet, a key without a value, or a gateway older than the command. It calls no
provider. `--json` prints the same for a script.

| Exit code | Meaning |
| --- | --- |
| 0 | It runs, or is starting |
| 3 | It does not run. When the last one crashed or was cut off, `status` says so |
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

Two files stand next to the settings file while the gateway runs, here for `config.toml`:

- `config.toml.lock`, which the gateway holds locked. The operating system lets go of the lock when the
  process ends, however it ends. The file stays behind, empty.
- `config.toml.run.json`, with the address, the process and a key made for this run. On Linux and macOS
  only you can read it. On Windows it has the access of its folder, as the secrets file has, so keep the
  settings in your own folder. An orderly stop removes it.

A second gateway with the same settings file is refused. The key opens the admin API from this computer
only, and nothing under `/v1`. Whoever can read it can read the secrets file next to it too, so do not
share the folder. When nothing can be written there, as in a read-only mount of a container, `serve` says
so and runs without the two files, and the other commands do not find it.
[Decision record 0015](adr/0015-commands-and-the-running-gateway.md) gives the reasons.
