# 0009. The web app and the admin API

## Status

Accepted, 2026-12-19. The owner approved the ten decisions of the
[milestone 4 plan](../plans/2026-12-19-m4-web-app-and-admin-api.md) as
recommended.

## Context

Decision record 0001 put the dashboard and playground in React and TypeScript,
in `web/`, embedded in the binary. The design mockup in `docs/frontend-design/`
draws the pages, for people with no technical background, and lists what the
gateway lacks for them: an admin API, a place for keys entered on a page,
saving and reloading settings, a usage log, prices, live health and sign-in.
Building them raises questions the design leaves open: the order of the work,
how the page is styled and built, how the page and the API share their types,
how the admin signs in, where state and secrets live, how a change takes
effect, which languages the page speaks, and how the page's look is tested.

## Decision

1. **Playground first.** Speak and Listen are built on the public API that
   exists (`/v1/audio/speech`, `/v1/audio/transcriptions`, `/v1/models`,
   `/v1/audio/voices`) before any admin API. With authentication on, the page
   asks for a gateway key and keeps it in memory for that tab only; the admin
   session replaces it later.
2. **Styling.** Every value of the design (colours, shadows, radii, spacing,
   type, timing) is a CSS custom property, with light and dark sets and Auto
   from the device. Tailwind CSS 4 reads them through `@theme`; components
   never write a raw colour.
3. **Components.** Our own building blocks on React Aria Components, which
   provide focus, keyboard, screen-reader and touch behaviour unstyled.
4. **Routing, data and types.** TanStack Router with typed search parameters
   and code splitting per page; TanStack Query for all server data; the admin
   API is described by OpenAPI generated from the Rust handlers, and the
   page's types are generated from that description and checked in CI.
5. **Sign-in.** One admin. The first `serve` prints a one-time setup link; the
   password is hashed with Argon2id; a session is an `HttpOnly`,
   `SameSite=Strict` cookie whose hash alone is stored. Admin pages and API
   answer only the same computer unless `[admin] allow_remote` is on, and then
   only over HTTPS.
6. **Storage.** One SQLite file (rusqlite, bundled SQLite) for the usage log,
   sessions, the admin password and access keys, in a crate of its own,
   `speakmux-store`.
7. **Keys entered on the page** go to a secrets file readable only by its
   owner and are referenced as `secret:NAME`; `env:NAME` keeps working. No key
   is ever sent back to the page.
8. **Changes apply without a restart.** A change is checked as `serve` checks
   a file, then the new chains replace the old ones; requests in progress
   finish on the old. `config.toml` keeps its comments and layout, a write is
   refused when the file changed on disk meanwhile, and the last ten versions
   are kept for Undo.
9. **Languages.** Every string goes through Lingui from the start; the page is
   in English first and translated into Hindi and Gujarati once its words
   settle. Text in Devanagari and Gujarati script shows correctly from the
   start, with self-hosted fonts loaded only when needed.
10. **Visual tests** compare screenshots with Playwright, with the reference
    images in the repository; no hosted service.

## Consequences

- Something people can use ships before any server state exists, and the web
  foundation is tested on endpoints that already work.
- Contributors work in two toolchains, as decision record 0001 already
  accepted; the binary still builds without Node, showing a short page that
  says how to build the web app.
- The page and the admin API cannot drift apart without CI failing.
- The gateway gains state of its own (a database file and a secrets file) and
  a way to change its configuration while running, which need care: atomic
  writes, file permissions, and a check before every change is applied.
- Admin pages reachable from another computer need HTTPS in front of the
  gateway; on the same computer they need nothing more.
