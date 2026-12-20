# Stage 4e: access keys for apps

**Goal:** An admin makes a key for each app on the web page, copies it once, and the app calls the gateway with it through the OpenAI SDK. Activity shows which app made each request. Turning a key off, or deleting it, makes the next request with it get 401. Home shows how to connect an app.

**Parent plan:** [2026-12-19-m4-web-app-and-admin-api.md](2026-12-19-m4-web-app-and-admin-api.md), stage 4e (Tasks 4e.1 and 4e.2). Built on stage 4d.

## Smaller choices, decided here

1. **The key:** `smx_` and 32 random bytes from the operating system, in base64url without padding (47 characters). It is shown once, in the answer that makes it. The store keeps its SHA-256 (a password hash is for passwords; a random key of 256 bits needs none), its last four characters, a name, when it was made, when it was last used and whether it is on.
2. **The name:** 1 to 60 characters, no control character, unique without regard to case. It names the app in Activity. At most 100 keys.
3. **Checking a key:** the hashes of the keys that are on are held in memory and replaced after every change; the hash of the key a request sends is compared with each of them in constant time, after the keys of `[server.auth]`, which keep working and show on the page as "in the settings file". A request is let through by either.
4. **Last used:** written at most once a minute per key, on a blocking thread, so that a busy app does not write on every request.
5. **Which app:** the usage log gains the key of each request (migration 4): the id of an access key, or the name of the variable of a key of `[server.auth]` (`env:NAME` gives `NAME`, never the value). Activity shows the access key's name as it is now, or the name it had when it was deleted, and filters by app.
6. **Keys only count while authentication is on.** While `[server.auth] enabled = false` (allowed on a loopback address only), any app on this computer is served without a key; the page says so and offers "Require a key", which writes `enabled = true` through the changes of stage 4d. Turning it off is refused when `listen` is not a loopback address, as the file check already refuses it.
7. **Authentication on with no key in the file is allowed when the gateway has a store,** which `serve` always has: keys can be made on the page. Until one is, no app is served, and Home and Health check say so with the next step. `check-config` notes it instead of refusing. A program that builds the gateway without a store keeps the rule as it was.
8. **Admin API:** `GET /admin/api/access-keys`, `POST /admin/api/access-keys` (answers the key once, with 201), `PATCH /admin/api/access-keys/{id}` (name, on), `DELETE /admin/api/access-keys/{id}`. The answer of every call but the `POST` holds no key; a test puts a marker in a key and looks for it in every answer, log line and the store.
9. **On the page:** Access keys lists the keys with their last four characters, when made and last used, a switch for on and off (with Undo) and Rename and Delete (with a confirmation). Making a key shows it once with Copy and a warning that it will not be shown again; it lives in that dialog's state only, never in the query cache or the page's storage. Home's "Connect an app" shows the base URL and a snippet for Python, JavaScript and curl.

## Tasks

1. Migration 4: the `access_keys` table and the key of each logged request; the store's calls for both.
2. Access keys in the server: making, hashing, the set in memory, the check in `require_key`, last used, the key in the usage log.
3. Authentication on with no key in the file, when the gateway has a store; `check-config`'s note; the change that turns authentication on and off.
4. The admin API for access keys, in the OpenAPI file, with tests of every way it can fail and markers in keys.
5. Pages: Access keys, "Connect an app" on Home, the app in Activity and its filter.
6. Browser journeys and screenshots, docs and changelog, the full check run.
