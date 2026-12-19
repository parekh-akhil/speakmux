# speakmux Milestone 4 (Web App and Admin API) Implementation Plan

## Outcome so far: what differs from this plan

The plan below is kept as it was written. Stage 4a changed these things for the stages after it; the [4a plan](2026-12-19-m4a-web-foundation-and-playground.md) has the rest.

- **Host check:** the gateway answers only loopback names while authentication is off, with no `[server] allowed_hosts`. With authentication on, any `Host` is answered, since a key is needed anyway. A setting for other names waits until someone needs one.
- **Binary size:** the budget is 2 MB, not 1.5 MB. Stage 4a measured 1.76 MB.
- **End-to-end tests** run against a fake provider of the OpenAI audio format, not recordings, and in a fourth project, a phone.
- **Storybook tests** are a Playwright run of axe over the built Storybook.
- **Not yet done:** Lighthouse CI, the licence check of npm packages, and `cargo xtask gen-api --check`, which comes with the admin API in 4b. eslint-plugin-jsx-a11y does not support ESLint 10 and is left out.

**Goal:** The approved frontend design becomes the real page of the gateway. `speakmux serve` serves it at `/`. Someone with no technical background can try voices and transcription (Speak, Listen), see what the gateway did and what it cost (Activity, Usage), and set it up (Services, Routes and voices, Health check, access keys for apps) without editing a file or restarting anything. The page is accessible, fast, works on a phone, a tablet and a desktop, in light and dark, and holds no secret it does not need.

**Architecture:** `web/` grows from the shell into a React single-page app, built by Vite into static files. `speakmux-server` embeds those files behind a feature, serves them with strict security headers, and gains an admin API under `/admin/api/` that only a signed-in admin can call. A new crate, `speakmux-store`, keeps the SQLite file that holds the usage log, admin sessions and access keys. `speakmux-core` gains comment-preserving edits of `config.toml`, a secrets file, and a reload that swaps the running chains without a restart. The admin API describes itself as OpenAPI, and the page's API types are generated from that description, so the two cannot drift.

**Tech Stack:** Web: React 19, TypeScript, Vite 8 (all already in `web/`), TanStack Router and TanStack Query, React Aria Components, Tailwind CSS 4, React Hook Form with Zod, Lingui, Vitest with Testing Library, MSW, Storybook, Playwright with axe-core. Rust: axum (already used), utoipa with utoipa-axum, rusqlite (bundled SQLite), argon2, toml_edit, arc-swap, and an embedding crate (Decision 11). Versions are confirmed against each project's own documentation when a stage starts; the versions seen on 2026-12-19 are listed in "Versions seen".

**Spec:** `docs/design.md` sections 5 (architecture), 5.4 (configuration and storage), 5.7 (audio handling), 5.8 (dashboard and playground) and 9 (order of work, milestones 4 and 5); decision record 0001 (Rust core, React dashboard); decision records 0003, 0006, 0007 and 0008; the design mockup in `docs/frontend-design/` (pull request 12), whose README lists the 13 gaps this plan closes; and decision record 0009, which Task 4a.1 writes from the section "Decisions" below.

**Depends on:** pull requests 10 (voices and languages) and 11 (Deepgram and Gemini) merged, because Speak lists voices, aliases and languages and the setup pages show all three providers; pull request 12 (the design mockup) merged, so the mockup sits on `main` next to the code that implements it.

## How this milestone is split

Design section 9 puts the admin API and dashboard shell in milestone 4 and the playgrounds, usage log and costs in milestone 5. This plan joins them and changes the order, so that something useful ships first and each stage ends with a page a person can use:

| Stage | What it builds | What can be shown at its end |
| --- | --- | --- |
| 4a | The web foundation, the gateway serving the page, and Speak and Listen on the endpoints that exist today | `speakmux serve`, open the address, speak a sentence with Groq, Deepgram and Gemini side by side, record a clip and read three transcripts, on a phone, in dark mode, with the keyboard alone |
| 4b | Admin sign-in, the store, the admin API for reading, OpenAPI and generated types | Sign in with the code `serve` prints; Home shows the real status and setup checklist; Health check shows the real problems with one fix each; Services and Routes and voices show what is configured; services that are resting say until when |
| 4c | The usage log, prices in the manifests, Activity and Usage | Every request, from apps and from the playground, in Activity with its attempts; Usage by service and model with estimated cost; a spreadsheet export; cost on each playground result |
| 4d | Changing settings from the page: keys, services, routes, voices, display names, applied without a restart | Add a Deepgram key, test it, put Deepgram first in a route, save, and the next request uses it; undo it; edit the file by hand and the page notices |
| 4e | Access keys for apps | Make a key for an app, copy the snippet, call the gateway with the OpenAI SDK, see the app's name in Activity, turn the key off and get 401 |
| 4f | Release quality | Screen-reader pass, every string translatable, budgets met, user guide with screenshots, the live run repeated through the playground and the usage log |

Like 2a to 2d, each stage gets its own step-by-step plan file when it starts, written from this one; this file fixes the stack, the rules every stage keeps, the order and the tasks. A stage's plan may split a task further but may not drop a rule below without the owner's decision.

## Decisions

Points marked **(owner)** set the order, add a dependency, choose how people sign in or where secrets live, or change design section 5.4. They need the owner's approval with this plan. Each has a recommended answer and the reason for it.

### 1. Playground first, on the endpoints that exist **(owner)**

Stage 4a builds Speak and Listen on `/v1/audio/speech`, `/v1/audio/transcriptions`, `/v1/models` and `/v1/audio/voices`, which work today, before any admin API exists. With `[server.auth] enabled = false` on a loopback address the page needs nothing more. With authentication on, the page asks for a gateway key and keeps it in memory for that tab only (never in storage); 4b replaces this with the admin session.

**Recommended: yes.** It is the part people want to touch first, it tests the whole web foundation (tokens, components, routing, embedding, security headers, end-to-end tests) on code that already works, and it needs no new server state.

### 2. Styling: design tokens in CSS variables, Tailwind CSS 4 on top **(owner)**

Every colour, shadow, radius, space, font and timing of the mockup becomes a CSS custom property in `web/src/styles/tokens.css`, with a light set, a dark set and Auto through `prefers-color-scheme`. Tailwind 4 reads them through `@theme`, so a class like `bg-panel` or `shadow-raised` is the token and nothing else. Components never write a raw colour.

- Alternative: CSS Modules over the same tokens. No new dependency and no class names in markup, but every contributor writes and names more CSS, and the spacing and type scales are kept by review instead of by the tool.
- **Recommended: Tailwind 4.** It is CSS-variable based, so the mockup's tokens map one to one; it ships only the classes used; and most frontend contributors already know it, which matters for an open-source project.

### 3. Components: React Aria Components underneath, our own building blocks on top **(owner)**

Dialogs, menus, switches, tabs, list boxes, sliders, tooltips, toasts, date ranges and the reorderable list of a route are built on React Aria Components, which handle focus, keyboard use, screen-reader names, touch and right-to-left text, and are unstyled. The look is ours, from the tokens. The mockup's "Building blocks" board becomes the Storybook of `web/src/ui/`.

- Alternative: Radix primitives (or shadcn/ui, which copies Radix-based code into the project). Also accessible and unstyled; fewer helpers for drag-and-drop with a keyboard alternative, number and date formatting, and grid keyboard navigation, all of which the Routes and Activity pages need.
- **Recommended: React Aria Components.** The strictest accessibility of the unstyled libraries, and the reorder, table and date-range pieces this design needs come with keyboard and screen-reader support built in.

### 4. Routing, server data and API types **(owner)**

- Routing: TanStack Router with file-based routes and automatic code splitting (its Vite plugin, `tanstackRouter({ target: 'react', autoCodeSplitting: true })`). Search parameters (page, range, filters, sort) are typed and validated, so a filtered Activity page is a link that can be shared and survives a reload.
- Server data: TanStack Query for every request: caching, retries, refetch on focus, polling for live status, and optimistic updates with Undo.
- API types: the admin API is described by OpenAPI, generated from the Rust handlers with utoipa and utoipa-axum. `cargo xtask gen-api` writes `web/src/api/openapi.json` and the TypeScript types from it (openapi-typescript), and CI fails if the committed files are out of date, as it does for `PROVIDERS.md`. The page calls the API through openapi-fetch, typed by those files.
- **Recommended: all three.** Types that come from the server's code cannot drift from it, and links that hold the page's state are part of a good experience.

### 5. Admin sign-in **(owner)**

Design section 5.4 says the dashboard needs an admin password set on first run. How:

- The first `serve` with no admin password prints a one-time setup link to the terminal, such as `http://127.0.0.1:8080/setup?code=...`, valid for one hour and one use. Only someone who can see the terminal can choose the password. `speakmux admin reset-password` (reading the new password from standard input) is the way back in.
- The password is stored as an Argon2id hash. Rules follow NIST SP 800-63B: at least 12 characters, no composition rules, paste and password managers allowed, checked against a short list of common passwords. Repeated failures slow down per address and overall.
- A session is a random 256-bit identifier in a cookie that is `HttpOnly`, `SameSite=Strict`, `Path=/`, and `Secure` when the page is served over HTTPS. The store keeps only its hash, with an idle limit (default 12 hours) and an absolute limit (default 7 days). Signing out deletes it.
- The admin page and API answer only requests from the same computer (a loopback peer address) unless `[admin] allow_remote = true`, and then only through HTTPS (a proxy in front, as `docs/configuration.md` already advises for a network address).
- **Recommended: yes to all four points.** One admin is what a self-hosted gateway has; the setup code stops someone else on the network from claiming it first; and keeping admin local by default means no one exposes it by accident.

### 6. One SQLite file, in a new crate **(owner)**

The usage log, the admin password hash, sessions and access keys live in `speakmux.db` next to `config.toml` (path set by `[store] path`). A new crate, `speakmux-store`, owns it with rusqlite and the bundled SQLite (so no system library is needed), migrations numbered in the crate, WAL mode, and every call on a blocking thread. `speakmux-core` does not depend on it.

- Alternative: sqlx. Async and checked at compile time, but heavier, and its compile-time checks need a database at build time or a prepared cache in the repository.
- **Recommended: rusqlite, bundled, in `speakmux-store`.** Small, synchronous code that is easy to test, and the core stays free of storage.

### 7. Provider keys entered on the page go to a secrets file **(owner)**

Design section 5.4 plans a `secrets.toml` with owner-only permissions. A key entered on the page is written there (file mode `0600` on Unix, the user's own access list on Windows) and referenced from `config.toml` as `secret:NAME`, next to the `env:NAME` references that keep working unchanged. A key is never sent back to the page after it is entered: the page shows its name, its last four characters, when it was added and its last test result.

- **Recommended: yes.** People who cannot set environment variables can still add a key; people who use environment variables see no change; and the key stays out of `config.toml`, so the file can be shared or committed.

### 8. Changes apply without a restart **(owner)**

Saving from the page (or "Reload from file" after a hand edit) checks the new configuration with the same loader and `serving_problems` as `serve`, builds the new chains, and swaps them in with arc-swap. Requests in progress finish on the old chains. Health state carries over for every target that did not change. A configuration with any problem is not applied, and the page shows the problems as Health check does.

`config.toml` is edited with toml_edit, so comments and layout stay. Each write is atomic (a temporary file, then a rename) and keeps the last 10 versions in a `backups` folder for Undo. Each read carries a version (a hash of the file); a write names the version it started from and is refused if the file changed on disk meanwhile, so a hand edit is never overwritten.

- **Recommended: yes.** "Safe to try" is a principle of the design, and a restart is the opposite of it.

### 9. The page in English first, ready for Hindi and Gujarati **(owner)**

Every string goes through Lingui from the first commit, with ICU plurals; numbers, money, dates, durations and relative times go through `Intl`. A pseudo-locale (longer, accented text) runs in tests to catch text that is not translated or does not fit. Hindi and Gujarati translations of the page itself are added once the words stop changing (after 4d), by a native speaker.

Independent of the page's language, text people type and read in Hindi and Gujarati shows correctly from 4a: Figtree and Gabarito have no Devanagari or Gujarati letters, so Noto Sans Devanagari and Noto Sans Gujarati are self-hosted with `unicode-range`, loaded only when such text appears, and text in a known language carries its `lang` attribute, so screen readers pronounce it right.

- Alternative library: react-i18next. Larger at run time, keys instead of source text, plurals through a plugin.
- **Recommended: Lingui, English first, both scripts rendered from 4a.**

### 10. Visual tests in the repository, with Playwright **(owner)**

Screenshots of every page and building block, light and dark, at 390, 834 and 1280 pixels wide, compared by Playwright's `toHaveScreenshot` in a pinned Linux container image, with the reference images committed. A change that alters a picture shows the difference in the pull request.

- Alternative: Chromatic (a hosted service with a free tier). Better review screens, but an outside account, a token in CI, and forks cannot run it.
- **Recommended: Playwright, in the repository.** Anyone can run it, forks included, and nothing leaves the project.

### 11. Smaller choices, decided here

- **Embedding:** the built files are embedded in the binary behind the `web-ui` feature, on in release builds. The crate is the first of memory-serve or rust-embed that passes `cargo deny check`; memory-serve is tried first because it serves precompressed brotli and gzip with `ETag`s for axum. Without the feature, or when `web/dist` is missing, `/` answers a short page saying how to build the web app, so Rust contributors never need Node.
- **Where things live:** the page at `/`, the admin API at `/admin/api/`, the public API at `/v1` as today. Every path the page uses that is not a file falls back to `index.html`; `/v1`, `/admin/api` and `/health` never do.
- **Fonts and icons:** self-hosted through Fontsource (Figtree, Gabarito, JetBrains Mono, and the two Noto families), subset, `font-display: swap`, with metric-matched fallbacks to avoid layout shift. No request leaves for Google Fonts, unlike the mockup. Icons from lucide-react, imported one by one.
- **Charts:** the mockup's bars, share bar and day bars are small SVG components of our own, each with a "Show as table" alternative. No chart library: none of the charts needs one, and each would cost more than the whole route's budget.
- **Tables:** TanStack Table for sorting and column logic, React Aria for keyboard navigation, pagination on the server with a cursor.
- **Motion:** CSS transitions and keyframes from the mockup's one easing curve; the View Transitions API between pages where the browser has it. No animation library. Everything moves only when `prefers-reduced-motion` does not ask otherwise.
- **Forms:** React Hook Form with Zod 4 schemas for instant feedback. The server's answer is the authority: its problems come back with the path of the field and are shown on that field.
- **Recording:** an AudioWorklet records the microphone and the page writes 16 kHz mono WAV, as design section 5.7 says, so the server needs no decoder. Word error rate is computed in the page from the reference text, after the same normalisation for every provider.
- **TypeScript:** stays at the version `web/` pins. A move to TypeScript 7 is a change of its own, after the router plugin, typescript-eslint and Vitest are confirmed to support it.
- **Live status:** polled by TanStack Query (every 10 seconds while the page is visible, at once on focus). Server-sent events wait until polling is shown to be too slow.
- **Unused code and licences:** knip in CI for unused files and exports; a licence check of npm dependencies against the same allow list as `deny.toml`.

### Not in this plan

Pass-through, outbound proxies and local models on the page (their milestones come later in design section 9); more than one admin, roles or single sign-on; storing request text or audio; push notifications; an installable offline app; streaming speech in the playground.

## Frontend structure

```
web/
  index.html               only the root element, the theme script and the fonts' preloads
  public/theme-init.js     sets light, dark or auto before the first paint (a file, so the CSP needs no inline script)
  src/
    main.tsx               mounts the app
    app/                   router, providers (query client, i18n, theme), shell (sidebar, rail, tab bar), error boundaries
    pages/                 file routes: __root, index (Home), speak, listen, activity, usage, services, routes, health, sign-in, setup
    features/              one folder per page: its components, hooks, queries and tests
    ui/                    building blocks: Button, Field, Switch, Badge, ServiceBadge, Spinner, Skeleton, Pagination,
                           Tabs, Toast, Tooltip, Dialog, EmptyState, Table, Waveform, BarChart, ShareBar, CodeBlock
    api/                   openapi.json and its generated types, the client (session, CSRF header, error mapping), query keys
    audio/                 recorder (AudioWorklet), WAV writer, resampler, word error rate
    i18n/                  Lingui configuration, catalogues (en, pseudo), Intl formatters
    styles/                tokens.css (light and dark), theme.css (Tailwind @theme), fonts.css, motion.css
  e2e/                     Playwright tests and the fixture that starts the real binary with replay providers
  .storybook/              the Building blocks board
```

The TanStack Router plugin is pointed at `src/pages`, so "routes" means only speakmux routes in this code. Each page folder is the only place that page's code lives; `ui/` knows nothing about speakmux.

Rust side:

```
crates/speakmux-server/src/web/      embedded files, security headers, the fallback to index.html (feature web-ui)
crates/speakmux-server/src/admin/    sign-in, sessions, CSRF and origin checks, one module per resource, OpenAPI
crates/speakmux-store/               SQLite: migrations, usage log writer, sessions, admin, access keys
crates/speakmux-core/src/config/edit.rs, secrets.rs, reload.rs
xtask: web (npm ci and build), gen-api (OpenAPI and TypeScript types, with --check)
```

## Global Constraints

Every constraint of the milestone 2c and 3 plans still holds for Rust code (no `unwrap` outside tests, docs on every public item, files under about 400 lines, the check list before every commit, conventional commits, no attribution lines, nothing that mentions private projects, devices, local paths, credentials, AI assistants or the development process). For the web app, these hold in every stage:

**Accessibility: WCAG 2.2 level AA, checked, not assumed.**
- Landmarks, one `h1` per page, a skip link, a visible focus ring that is never hidden under the phone tab bar, a toast or a sticky bar (2.4.11), and focus moved to the page heading after navigation.
- Everything works with a keyboard alone. Reordering a route by dragging also has Move up and Move down buttons (2.5.7). Every target is at least 44 by 44 pixels (above 2.5.8's 24).
- Sign-in allows paste and password managers and asks no puzzle (3.3.8). Help sits in the same place on every page (3.2.6).
- Loading, saving and results are announced through live regions; skeletons carry `aria-busy`; toasts do not steal focus and stay until dismissed when they hold an Undo.
- Colour is never the only signal: every status has words or an icon. Every token pair meets 4.5:1 for text and 3:1 for shapes, in light and dark; a test computes the contrast of every pair from `tokens.css`.
- Every chart has a table alternative. The page reflows at 320 pixels wide and at 200% zoom without sideways scrolling, except inside tables.
- Tested with axe-core on every page in both themes and both layouts, and by hand with NVDA and Firefox, VoiceOver and Safari (macOS and iOS), and TalkBack and Chrome, once per stage.

**Performance budgets, enforced in CI.**
- JavaScript for the first page: at most 150 KB compressed (gzip). Each page's own chunk: at most 60 KB. CSS: at most 35 KB. Latin fonts: at most 120 KB; the Devanagari and Gujarati fonts load only when needed.
- On the built app served by the binary, on a mid-range laptop profile: Largest Contentful Paint under 1.5 s, Interaction to Next Paint under 200 ms, Cumulative Layout Shift under 0.05 (skeletons take the size of what they stand for). Lighthouse CI checks performance, accessibility and best practices at 95 or above.
- The embedded files add at most 1.5 MB to the release binary.
- Lists over 100 rows are virtualised; Activity never asks for more than one page at a time.

**Responsive.** The mockup's layouts: phone up to 760 pixels (top bar, bottom tab bar, tables as cards), tablet up to 1100 (icon rail), desktop above. Cards use container queries, so a card fits its column and not only the window. Safe-area insets are respected under the tab bar. Tested at 390, 834, 1280 and 1920 pixels wide.

**Theming.** Light, Dark and Auto (the default, following the device), saved in `localStorage` (a preference, not a secret) and applied by `theme-init.js` before the first paint, so the page never flashes. `color-scheme` and `theme-color` follow the theme.

**Every state is drawn.** Each view that loads data has loading (skeleton), empty (what it means and the one next step), error (what happened, Try again, and details for developers folded away), partial (some services answered) and stale (the gateway stopped answering: a banner, data kept, retried) states. Each page has an error boundary that keeps the shell and the menu working. Changes show at once and can be undone; a failed save rolls back and says why. The microphone has states for asking, refused (how to allow it in this browser) and not available.

**Security.**
- Response headers on the page: `Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; media-src 'self' blob:; worker-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `Permissions-Policy: microphone=(self), camera=(), geolocation=()`, `Cross-Origin-Opener-Policy: same-origin`, `Cross-Origin-Resource-Policy: same-origin`. A test holds every page to the policy with no violation reported.
- No CORS headers, ever: the page is served by the gateway itself.
- Every admin request that changes something must carry `X-Speakmux-Request: 1` and come from the gateway's own origin (`Origin`, or `Sec-Fetch-Site: same-origin`); a cookie alone is never enough.
- The `Host` of every request, public API included, must be a name the gateway answers to (its `listen` address, `localhost`, and names listed in `[server] allowed_hosts`). This closes DNS rebinding, which today would let a web page reach a gateway on a loopback address with authentication off. A cross-site browser request (`Sec-Fetch-Site: cross-site`) to `/v1` is refused while authentication is off.
- No secret is ever stored by the page: not in `localStorage`, `sessionStorage`, IndexedDB, the URL or a log. The admin API never returns a provider key or an access key after the answer that creates it.
- No `dangerouslySetInnerHTML`, no `eval`, no third-party script, no request to another origin. ESLint enforces the first two.

**Testing.**
- Unit and component tests with Vitest and Testing Library, written against roles and labels, never class names; MSW mocks the admin and public APIs from handlers typed by the generated types, shared with Storybook.
- Every building block has stories for each state, run as tests with the Storybook Vitest and accessibility add-ons.
- End-to-end tests with Playwright in Chromium, Firefox and WebKit, against the real binary started with replay providers (the recordings the Rust tests already use), so no test calls a real provider or needs a key. Each user journey of the stage's demo is one test.
- axe-core runs inside every end-to-end page visit. Visual tests as Decision 10 says.
- Rust: admin API tests in the style of `crates/speakmux-server/tests`, including every way to fail sign-in, CSRF and origin checks, a session that has expired, and markers placed in keys to prove they never come back.

**CI.** The `web` job gains: knip, the licence check, the bundle budget (size-limit), the Storybook tests, and `cargo xtask gen-api --check`. A new `web-e2e` job builds the binary with `web-ui`, runs Playwright with axe in three browsers, the visual tests in the pinned container, and Lighthouse CI. Playwright traces and screenshots are kept as artifacts when a test fails.

**Documentation.** `web/README.md` (how to run the page against a local gateway, the structure above, how to add a page or a building block); `docs/dashboard.md`, a user guide with screenshots taken by the Playwright tests so they never go out of date; `docs/api.md` gains the admin API, linking the OpenAPI file; `CONTRIBUTING.md` gains the web checks; decision record 0009.

## Review Focus

1. No provider key, access key, password, session identifier or setup code appears in an answer after the one that creates it, in a log line, in the page's storage, in a URL or in an error. Test with markers in each.
2. A change request without the `X-Speakmux-Request` header, from another origin, with an expired or forged session, or from a remote address while `allow_remote` is off is refused and changes nothing.
3. A request with a `Host` the gateway does not answer to is refused on every path.
4. A configuration with a problem is never applied: the running chains stay as they were, and the page shows the problems.
5. A save that started from an older version of `config.toml` than the one on disk is refused, and the file is unchanged. Comments and layout of a hand-written file survive an edit from the page.
6. The usage log never slows a request: when its queue is full, entries are dropped and counted, and the request is answered as before.
7. Every page passes axe with no violation, in both themes and both layouts, and every journey works with the keyboard alone.

## Stage 4a: foundation and the playground

### Task 4a.1: Decision record 0009

Write `docs/adr/0009-web-app-and-admin-api.md` from the decisions above as approved, and link it from the design's sections 5.4 and 5.8 and from section 9, which gains this milestone's stages in place of the old items 4 and 5. **Commit** `docs: propose decision record 0009 on the web app and admin API`.

### Task 4a.2: Tokens, themes and fonts

**Files:** `web/src/styles/`, `web/public/theme-init.js`, `web/src/app/theme.tsx`

Every value of the mockup's tokens (area colours, surfaces, text, shadows at three depths, radii, spacing, type scale, easing) in `tokens.css`, light and dark; Tailwind's `@theme` over them; self-hosted fonts with `unicode-range`; the theme switch. Tests: contrast of every pair; no flash of the wrong theme; Auto follows the device.

### Task 4a.3: Building blocks

**Files:** `web/src/ui/`, `web/.storybook/`

Every element of the mockup's Building blocks board on React Aria Components, each with stories for every state and an accessibility test. **Demo:** the Storybook is the board, in light and dark.

### Task 4a.4: Shell, routing and the states every page shares

**Files:** `web/src/app/`, `web/src/pages/__root.tsx`

The menu (sidebar, rail, bottom tab bar), page header with its area colour, skip link, focus on navigation, error boundary, the gateway-unreachable banner, i18n set up with the pseudo-locale. Pages that need the admin API are not in the menu until their stage.

### Task 4a.5: The gateway serves the page

**Files:** `crates/speakmux-server/src/web/`, `xtask/src/web.rs`, `crates/speakmux/Cargo.toml`

The `web-ui` feature, the embedded files with compression and caching (`index.html` never cached, hashed files cached for a year), the fallback to `index.html`, the headers of "Security", the page shown when the web app is not built. `cargo xtask web` builds `web/dist`. Release CI builds the web app first.

### Task 4a.6: Host and origin checks

**Files:** `crates/speakmux-server/src/` (a layer before routing), `crates/speakmux-core/src/config/` (`allowed_hosts`)

As "Security" says, for every path. Tests: a rebinding `Host`, a cross-site `POST` with authentication off, and the names that must keep working.

### Task 4a.7: Speak

**Files:** `web/src/features/speak/`

Text with sample texts in English, Hindi and Gujarati; up to three services and voices from `/v1/models` and `/v1/audio/voices`; More options (format, speed, language, route); one request per choice in parallel, each result with a player, waveform, which service answered, the time taken, the audio length, a download, and any skipped service with the reason from the routing headers. The gateway key prompt of Decision 1.

### Task 4a.8: Listen

**Files:** `web/src/features/listen/`, `web/src/audio/`

Record (16 kHz mono WAV) or choose a file, or the sample clip; up to three services; each result with the transcript, the detected language, the time taken and copy; the reference text and word error rate per service. Microphone states as "Every state is drawn" says.

### Task 4a.9: End-to-end tests and CI

**Files:** `web/e2e/`, `.github/workflows/`

The fixture that starts the binary with replay providers; journeys for Speak and Listen (keyboard only, phone size, dark); axe; visual tests; Lighthouse CI; budgets. **Demo of 4a** as in the table.

## Stage 4b: sign-in and seeing the gateway

### Task 4b.1: The store

**Files:** `crates/speakmux-store/`

The crate, the database file, migrations, WAL mode, the blocking-thread wrapper, `[store] path` in the configuration and in `check-config`.

### Task 4b.2: Admin password, setup code and sessions

**Files:** `crates/speakmux-server/src/admin/auth.rs` and beside it, `crates/speakmux/src/admin.rs`

Decision 5 in full, with `speakmux admin reset-password`. Tests for every failure in Review Focus 2.

### Task 4b.3: OpenAPI and generated types

**Files:** `crates/speakmux-server/src/admin/openapi.rs`, `xtask/src/gen_api.rs`, `web/src/api/`

utoipa over the admin routes, `cargo xtask gen-api` and its `--check`, the typed client with the CSRF header and one error shape.

### Task 4b.4: Read endpoints

**Files:** `crates/speakmux-server/src/admin/`

Status (version, uptime, address, setup checklist), services (each entry, kind, models, keys by name with set or not set, never a value), routes (chains with steps and targets, effective switches), voices and languages, live health (a read-only snapshot of each chain's health tracker: resting, until when, why), and check-config as data: each problem with its code, message, position and a suggested fix. `check-config` and this endpoint share one function, so they never disagree.

### Task 4b.5: Pages: sign-in, setup, Home, Health check, and read-only Services and Routes

**Files:** `web/src/pages/`, `web/src/features/`

As the mockup draws them; editing controls appear in 4d. The playground moves to the session: `POST /admin/api/playground/speech` and `/transcriptions` run the public handlers for a signed-in admin, so the browser never holds a gateway key, and the gateway key prompt of 4a is removed.

### Task 4b.6: Display names

**Files:** `crates/speakmux-core/src/config/`

An optional `display_name` on provider entries, chains and voice aliases, shown by the page in place of the name in the file.

## Stage 4c: usage log, prices, Activity and Usage

### Task 4c.1: The usage log

**Files:** `crates/speakmux-store/src/usage.rs`, `crates/speakmux-server/src/` (where a request ends)

One row per request (time, source app or playground, access key, side, model asked, route, service and model that answered, outcome code, status, time taken, audio seconds or characters, language, estimated cost) and one per attempt. A bounded queue and a batch writer, as Review Focus 6 says. `[usage] enabled` (default on) and `retention_days` (default 90). No text and no audio are stored.

### Task 4c.2: Prices in the manifests

**Files:** each `provider.toml`, the manifest schema, `xtask` check

Per model: unit (per minute of audio, per million characters), price in US dollars, the page it comes from and an `as_of` date. `check-manifests` refuses a price without both. Costs are shown as estimates "as of" that date.

### Task 4c.3: Activity and Usage endpoints and pages

**Files:** `crates/speakmux-server/src/admin/usage.rs`, `web/src/features/activity/`, `web/src/features/usage/`

Activity: requests over a range, filters, cursor pagination, the attempts of one request. Usage: totals by service and by model (requests, failures, minutes, characters, time taken, cost), by day, and a CSV export. Playground results gain their estimated cost.

## Stage 4d: changing settings

### Task 4d.1: Editing `config.toml` and the secrets file

**Files:** `crates/speakmux-core/src/config/edit.rs`, `secrets.rs`

Decisions 7 and 8: toml_edit, versions, atomic writes, backups, `secret:NAME` references, file permissions. Tests: a hand-written file with comments keeps them through every edit; a write against an older version is refused; a secrets file with wider permissions is refused at start with the fix.

### Task 4d.2: Reload without a restart

**Files:** `crates/speakmux-core/src/config/reload.rs`, the server's state

arc-swap of the built gateway; health carried over; requests in progress finish on the old chains; a failed check applies nothing. Also `POST /admin/api/config/reload` for hand edits.

### Task 4d.3: Write endpoints and key test

**Files:** `crates/speakmux-server/src/admin/`

Add, change and remove services and keys; test a key (the cheapest read the provider offers, such as its model or voice list, never a paid call); change routes, their order and switches; voices and display names; undo to a backup. Each answers with the new version and the check's result.

### Task 4d.4: Services, Routes and voices pages, editable

**Files:** `web/src/features/services/`, `web/src/features/routes/`

As the mockup: add a service in three steps, test the key, turn a key off with Undo; reorder a route with drag or buttons; changes wait in a bar with Save and Undo; a conflict with a hand edit says so and offers to reload.

## Stage 4e: access keys for apps

### Task 4e.1: Access keys in the store and in the gateway

**Files:** `crates/speakmux-store/src/access_keys.rs`, `crates/speakmux-server/src/auth.rs`

A key is a prefix and 32 random bytes; the store keeps its SHA-256 hash (enough for a random key; a password hash is for passwords) and compares in constant time. Name, created, last used (written at most once a minute), on or off. Keys from `[server.auth]` keep working and show as "set in the settings file". The usage log records which key made each request.

### Task 4e.2: Access keys on the page and connecting an app

**Files:** `web/src/features/access-keys/`, Home

Make a key (shown once, with copy, and a warning that it will not be shown again), turn it off and on, rename, delete with confirmation. Home's "Connect an app" shows the base URL and a snippet for the OpenAI SDK in Python and JavaScript and for curl.

## Stage 4f: release quality

- **Task 4f.1: Accessibility pass.** The screen-reader tests of "Accessibility", fixes, and a short accessibility statement in `docs/dashboard.md`.
- **Task 4f.2: Translations ready.** Every string extracted; the pseudo-locale passes every end-to-end test; the catalogue is ready for Hindi and Gujarati translators.
- **Task 4f.3: Budgets and binary size.** Every budget of "Performance" met, with the numbers in the pull request.
- **Task 4f.4: Documentation.** As "Documentation" says, with screenshots from the tests.
- **Task 4f.5: Live run through the playground and the usage log.** Design section 7 asks that capabilities already `done` are verified again once the usage log and the playground exist. A script and a checklist for the owner's computer, where the keys are; the live run itself is the owner's.

## Versions seen

On 2026-12-19, from npm and crates.io. Each stage confirms them again in the project's own documentation before use, and stops and reports if `cargo deny check` or the licence check rejects one.

| Package | Version | Package | Version |
| --- | --- | --- | --- |
| react | 19.3.1 | @tanstack/react-router | 1.171.0 |
| vite | 8.4.4 | @tanstack/router-plugin | 1.170.1 |
| vitest | 5.1.2 | @tanstack/react-query | 5.108.9 |
| tailwindcss, @tailwindcss/vite | 4.3.5 | react-aria-components | 1.23.0 |
| react-hook-form | 7.94.0 | zod | 4.6.7 |
| @lingui/core | 6.13.0 | msw | 3.0.12 |
| storybook | 11.0.7 | @playwright/test | 1.66.1 |
| @axe-core/playwright | 4.14.1 | openapi-typescript | 7.13.0 |
| openapi-fetch | 0.17.0 | @tanstack/react-table | 9.3.1 |
| utoipa | 6.0.0 | utoipa-axum | 0.3.0 |
| rusqlite | 0.44.0 | argon2 | 0.6.0 |
| toml_edit | 0.25.22 | memory-serve | 2.4.0 |
| rust-embed | 8.14.0 | | |
