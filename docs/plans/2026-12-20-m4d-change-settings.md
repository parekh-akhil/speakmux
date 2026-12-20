# Stage 4d: changing settings from the page

**Goal:** An admin changes the gateway's settings on the web page and the next request uses them, without a restart: add a service with its key, test a key, turn a key off and on, reorder a route, flip its switches, rename what the page shows. Every change can be undone, a hand edit of `config.toml` is never overwritten, and a configuration with a problem is never applied.

**Parent plan:** [2026-12-19-m4-web-app-and-admin-api.md](2026-12-19-m4-web-app-and-admin-api.md), stage 4d (Tasks 4d.1 to 4d.4) and Decisions 7 and 8. Built on stage 4c.

## Smaller choices, decided here

1. **Where the files are:** the secrets file is `secrets.toml` and the backups are in the folder `backups`, both next to the configuration file. Neither has a setting of its own.
2. **The secrets file:** one line per key, `NAME = "value"`, written only by the gateway. On Unix it is created with mode `0600`, and the gateway refuses to start while it can be read by anyone but its owner, with the `chmod` that fixes it. On Windows the file is created in the user's own folder and its permissions are not checked. Nothing reads a value back out: the page sees a key's name, its last four characters, when it was added and its last test.
3. **`secret:NAME`:** a credential or a gateway key may be written `secret:NAME` next to `env:NAME`, with the same rule for names. `check-config` and `serve` read the secrets file to resolve it; a missing name is a problem as an unset variable is.
4. **A change is a batch:** the page sends the version it started from and a list of changes. They are applied to the text with `toml_edit`, so comments and layout stay; then the new text is loaded, checked as `serve` checks it, and its chains are built. Only if all of that passes is anything written: first the secrets file, then a backup of the old configuration, then the new configuration (each to a temporary file, then renamed). Then the gateway switches to it.
5. **The version:** the SHA-256 of the file's bytes, in hex. A change names the version it started from; if the file on disk has another, nothing is written and the answer is 409 `config_changed`, so a hand edit is never overwritten. The page then offers to reload from the file.
6. **Undo:** the newest backup is restored, then removed, so Undo again goes one step further back. Ten backups are kept. Undo is checked and built as a change is. Keys added to the secrets file stay there after an Undo: they are not in use, and the page can turn them on again.
7. **Reload:** each request is served by the router of the newest state; a request in progress finishes on the state it began with. A reload that finds a problem applies nothing and answers with the problems, as Health check shows them. The settings that only take effect at a restart (`listen`, `max_connections`, `header_read_timeout_ms`, `write_timeout_ms`, `shutdown_grace_ms`, `[admin]` and `[store]`) are named in the answer when they changed.
8. **Health carries over:** a cooldown or a failure count of a target stays when its route keeps its name and the target keeps its service, kind, base URL, key reference and model. Anything else starts fresh. The usage log carries on unchanged.
9. **Testing a key:** a list call that costs nothing, `GET {base_url}/models` with the key, for the OpenAI-compatible kinds (`groq`, `openai_compatible`). 200 is "works", 401 and 403 "rejected", anything else "could not tell" with the status. A kind that has no such call says it cannot be tested. A key can be tested before it is saved. The result and its time are kept in the store for keys in use.
10. **Turning a key off:** its reference leaves the service's list; a key from the secrets file stays there and the page lists it as off, with "Turn on". The last key of a service cannot be turned off, because a service needs one: the check refuses it and the page says so.
11. **Routes:** the steps of a route and the services of a step move with Move up and Move down buttons, which work from the keyboard; the retry, fallback and health switches of a route are written as `enabled` in its own `[chains.NAME.retry]`, `[chains.NAME.fallback]` and `[chains.NAME.health]`. Changes wait in a bar with Save and Discard; Save sends them as one batch.
12. **Display names:** of services and routes, written as `display_name`; an empty name removes it. Voice display names wait for voice aliases (plan 2d), which this stage is not built on.
13. **The log:** each saved change, reload and undo logs one line with the kinds of change and the new version, never a value.

## Tasks

1. `secret:NAME` references and the secrets file in `speakmux-core`, read by `check-config` and `serve`, with the permission check.
2. Editing `config.toml` with `toml_edit`: the changes, the version, atomic writes and backups.
3. Health carried from one set of chains to the next.
4. The key test in the provider adapters and the registry.
5. Migration 3 of the store: what the page knows of each key (added, last test).
6. The server switches state per request; `POST /admin/api/config/changes`, `/config/reload`, `/config/undo`, `/keys/test`; `GET /admin/api/config` and `/kinds`; services show their keys' details, in the OpenAPI file.
7. Pages: add a service in three steps with a key test, test and turn keys off and on with Undo, display names, routes reordered and switched with a Save bar, a hand edit noticed with an offer to reload, Reload from file on Health check.
8. Tests at each level, browser journeys and screenshots, docs and changelog.
