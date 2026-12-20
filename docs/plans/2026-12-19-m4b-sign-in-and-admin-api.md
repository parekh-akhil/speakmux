# speakmux Milestone 4b (Sign-in and Seeing the Gateway) Implementation Plan

**Goal:** The web page belongs to one admin. The first `speakmux serve` prints a one-time setup link; whoever can read the terminal chooses the admin password there, then signs in. Home shows the real state of the gateway and what is left to set up, Health check lists every problem of the configuration with a fix for each and every service that is resting, and Services and Routes show what is configured. Speak and Listen run through the admin's session, so the browser never holds a gateway key.

**Architecture:** A new crate, `speakmux-store`, keeps `speakmux.db` (SQLite through rusqlite, bundled): the admin password hash and the sessions. `speakmux-server` gains an `admin` module under `/admin/api/`: sign-in, setup and sign-out, a session layer with the CSRF and origin checks, the read endpoints, and the playground endpoints, all described by OpenAPI through utoipa. The connection loop hands each request its peer address, so the admin API can answer the same computer only. `cargo xtask gen-api` writes the OpenAPI file into `web/src/api/`, and `npm run gen:api` the TypeScript types the page is typed by.

**Tech Stack:** as the [milestone 4 plan](2026-12-19-m4-web-app-and-admin-api.md) lists: rusqlite (bundled), argon2, utoipa and utoipa-axum on the Rust side; openapi-typescript and openapi-fetch on the page.

**Spec:** the milestone 4 plan (decisions 4, 5 and 6, "Global Constraints", "Review Focus", stage 4b), [decision record 0009](../adr/0009-web-app-and-admin-api.md), and the Sign in, Home, Health check, Services and Routes pages of the design mockup.

**Depends on:** stage 4a (pull request 13).

## Choices this plan settles

The milestone plan leaves these open; they follow its rules and change nothing it decided.

1. **The setup code travels in the fragment.** `serve` prints `http://<listen>/setup#code=<code>`. A fragment never reaches a server, a log line or a `Referer`; the page reads it and posts it once. The code is 128 random bits, kept in memory as a hash, good for one hour and one use; a new `serve` prints a new one while no password is set.
2. **`[store] path`** defaults to `speakmux.db` in the folder of the configuration file. A relative path starts at that folder too, so the gateway finds the same file wherever it is started from.
3. **`[admin]`** has `allow_remote` (default `false`) only. The session limits, 12 hours idle and 7 days in all, are constants: a setting for them can come when someone needs one.
4. **Sign-in is always needed for the page's admin API**, with or without `[server.auth]`. The public API keeps its own rules. Speak and Listen move to `/admin/api/playground/speech` and `/admin/api/playground/transcriptions`, which run the same handlers as `/v1`.
5. **Slowing down failures:** after 5 failed sign-ins from one address, each further try from it is refused with 429 and `Retry-After` for one second, doubling up to 60 seconds; after 50 failures in an hour from all addresses together, every try is refused until 5 seconds after the last failure. Refusing at once, instead of holding the request open, keeps a flood of tries from tying up the server. The counts live in memory.
6. **Common passwords** are refused from a short list kept in the crate, together with a password that is one character repeated or that contains `speakmux`.
7. **Voices and languages** (Task 4b.4 of the milestone plan) and display names on voice aliases wait for the voice aliases of plan 2d, which are not on `main` yet. Display names come for providers and chains.

## Global Constraints

Every rule of the milestone 4 plan applies. In addition:

- No password, setup code or session identifier is written to a log line, an answer after the one that creates it, the page's storage or a URL the server sees. Tests place markers in each and look for them everywhere.
- A request that changes something (`POST`, `PUT`, `PATCH`, `DELETE` under `/admin/api/`) needs `X-Speakmux-Request: 1` and `Sec-Fetch-Site: same-origin` or an `Origin` that is the gateway's own; otherwise 403 and nothing changes. Sign-in and setup are such requests too.
- Without `allow_remote`, a request to `/admin/api/` from a peer that is not a loopback address gets 403. With it, the session cookie is `Secure`, so it travels only over HTTPS.
- The store is opened before the address is bound, so a file that cannot be opened stops `serve` with one line, as any other problem.

## Tasks

### Task 1: Settings

**Files:** `crates/speakmux-core/src/config/`, `crates/speakmux/src/report*.rs`

`[store] path`, `[admin] allow_remote`, and `display_name` on provider entries and chains: loaded, checked (a display name is 1 to 60 characters with no control character), and printed by `check-config`.

### Task 2: The store

**Files:** `crates/speakmux-store/`

Open or create the file with owner-only permissions, WAL mode, foreign keys, numbered migrations in the crate, and every call on a blocking thread. The admin password hash, set and read; sessions, created from a hash of the identifier, read with their idle and absolute limits, touched, deleted, and pruned.

### Task 3: Peer address and the admin layer

**Files:** `crates/speakmux-server/src/listen.rs`, `crates/speakmux-server/src/admin/`

The connection loop inserts the peer address into each request. The admin layer refuses a remote peer without `allow_remote`, a change without the header and origin, and a request without a valid session where one is needed.

### Task 4: Setup, sign-in and sign-out

**Files:** `crates/speakmux-server/src/admin/auth.rs` and beside it, `crates/speakmux/src/admin.rs`, `crates/speakmux/src/serve.rs`

Choices 1, 5 and 6; Argon2id with the crate's default parameters; the cookie of decision 5; `speakmux admin reset-password --config <PATH>`, which reads the new password from standard input and ends every session. Tests for every failure of Review Focus 2.

### Task 5: Read endpoints and the playground

**Files:** `crates/speakmux-server/src/admin/`

`status` (version, uptime, address, authentication, setup checklist), `services` (each entry: kind, display name, models by side, keys by variable name with set or not set), `routes` (each chain: kind, display name, deadline, steps and targets, effective switches), `health` (each target of each chain: available, or resting until when and why) and `problems` (what `check-config` would print, as data: code, message, line and column, and a suggested fix). `check-config` and `problems` share one function. The playground endpoints run the public handlers.

### Task 6: OpenAPI and generated types

**Files:** `crates/speakmux-server/src/admin/openapi.rs`, `xtask/src/gen_api.rs`, `web/src/api/`

utoipa over the admin routes; `cargo xtask gen-api` writes `web/src/api/openapi.json`, and `--check` fails when it is out of date; `npm run gen:api` writes `web/src/api/admin.d.ts` with openapi-typescript; the page's client is openapi-fetch with the CSRF header and one error shape.

### Task 7: Pages

**Files:** `web/src/pages/`, `web/src/features/`

Setup and Sign in; Home with the real status and checklist; Health check; Services and Routes, read-only; Speak and Listen through the session, without the key prompt; Sign out in the menu. Component tests, end-to-end journeys (set up, sign in, sign out, see a problem, see a resting service) with axe, and new screenshots.

### Task 8: Docs and CI

`docs/api.md` gains the admin API, `docs/configuration.md` the new settings, the README and `web/README.md` the sign-in; the changelog; CI runs `gen-api --check` and checks the generated types.
