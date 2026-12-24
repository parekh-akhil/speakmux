# 0015. The commands and the running gateway

## Status

Accepted, 2026-12-24. The owner took the suggested answers of the
[stage 6e plan](../plans/2026-12-24-m6e-command-line.md), and asked for
`speakmux web` and for help at every level.

This record adds to [record 0009](0009-web-app-and-admin-api.md), whose point 5
says who may call the admin API: a command of the user who runs the gateway may
too (point 3 below). Number 0014 is kept for live transcription, which is
planned in [stage 6d](../plans/2026-12-23-m6d-streaming.md).

## Context

The gateway ran in an open terminal only, and no command could ask it anything.
People use it from their own projects, so it has to run in the background, and
short commands have to start, stop, check and set it up. The web page already
changes settings through the admin API, which needs a password and refuses
whatever does not come from the page.

## Decision

### 1. One settings file for every command

Without `--config` a command reads `config.toml` in the home folder of speakmux,
`.speakmux` in the user's own folder or the folder `SPEAKMUX_HOME` names. It no
longer reads the current folder, where a project may keep a `config.toml` of its
own; a message points to one that is there.

### 2. A lock says whether a gateway runs

The gateway holds a file next to its settings file locked for as long as it
runs. The operating system lets go of the lock when the process ends, however it
ends, so nothing has to be cleaned up after a crash. A process number alone is
never trusted: after a crash it may belong to another program. The lock is named
after the settings file, because one folder may hold several.

### 3. A key for each run lets the commands in

At each start the gateway makes 256 random bits, keeps their hash, and writes the
key with its address to a second file, which on Unix only its owner may read.
A command sends the key as `Authorization: Bearer`.

- It opens `/admin/api/` only, never `/v1/`, and only from this computer, even
  with `allow_remote` on.
- It needs no session, no `X-Speakmux-Request` and no origin. Those protect the
  cookie of a browser, and a page of another site cannot read the file.
- A wrong key is refused, whatever cookie comes with it.
- `POST /admin/api/stop` and `POST /admin/api/setup-link` take this key and no
  session, so nothing that reaches the page can stop the gateway.

Whoever can read the file can read `secrets.toml` and the store beside it, and
could set a new admin password. The key gives nothing away that they did not
have. Asking for the admin password at each command was the other way: it would
have stopped scripts, and not such a person.

While no gateway runs, a command that changes settings answers itself: it builds the
same application in its own process and calls it without a network, holding the lock
so that none starts meanwhile. There is one implementation of each change.

### 4. Every way to stop is the same stop

Ctrl+C, `SIGTERM` and `speakmux stop` each end the listener, let requests finish
within `shutdown_grace_ms`, and give exit code 0. `SIGTERM` used to cut requests
off, which is what `docker stop`, systemd and launchd send.

### 5. Help at every level

`help` works after any command, each help ends with examples, and a wrong command
is followed by the help of the level it got to. A test walks every command and
fails for one without a help text or an example.

### 6. The system runs it in the background, as the user

`speakmux start` uses what each system has for a program of a user: a systemd
user service, a launchd agent, or on Windows a hidden process with an entry in
the user's list of startup apps. None needs an administrator, and the gateway
reads and writes the user's files as the user. A Windows service would need an
administrator and run as another account; a process that speakmux watches itself
would be a second thing to keep alive.

- The service runs `speakmux serve --background`, so there is one way to serve.
- Settings that name environment variables are refused: they would work from the
  terminal and fail at the next sign-in or after a crash.
- An exit code of 1, for settings or an address that do not work, is not answered
  with another start.

## Consequences

- The web page and the commands change settings in one place, with one check for a
  file that changed meanwhile.
- Two more files stand next to the settings file. The lock stays after a stop.
- Someone who ran `speakmux serve` next to a `config.toml` now has to add
  `--config config.toml` or move the file. There is no release yet, so this breaks
  no installed copy.
- On Windows the key is as private as the folder is, as with the secrets file.
