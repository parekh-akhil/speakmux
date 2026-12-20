# speakmux Milestone 4a (Web Foundation and Playground) Implementation Plan

## Outcome: what differs from this plan

The plan below is kept as it was written. These things were built differently:

- The embedded files use rust-embed, not memory-serve. It and the crates it brings carry only MIT and Apache-2.0 licences, which `deny.toml` allows. A Vite plugin writes a Brotli copy of each text file that compresses, and the gateway sends it when the browser takes Brotli. No gzip copy is kept.
- The page is answered for `GET` and `HEAD` of `/`, of an embedded file, and of any other path outside `/v1` and `/health` whose `Accept` asks for HTML. Other paths keep the `not_found` error of the API, so a mistyped API path still gets JSON. The page and its files are served without a gateway key; the API still needs one.
- The Content Security Policy allows one inline style by its hash: the rule React Aria Components adds for touch input. The same rule is also in `app.css`.
- The Host check accepts loopback names and addresses only, with no setting for other names. A request with two `Host` headers is refused too. `forbidden_host` is the seventeenth code.
- eslint-plugin-jsx-a11y does not support ESLint 10, so it is not used. axe on every page and every story covers what it would have caught.
- The Storybook accessibility add-on shows axe while a story is open. The check of every story is a Playwright run of axe over the built Storybook, in light and dark (`npm run test:stories`), not the add-on's test runner. The building blocks have no screenshots of their own; the twelve page screenshots show most of them.
- Component tests are on the Speak and Listen pages, by role and label, with MSW in place of the gateway. The building blocks have no separate tests.
- The end-to-end tests run the gateway against a small fake provider of the OpenAI audio format (`web/e2e/fake-provider.mjs`), not the Rust tests' recordings, which the binary cannot replay. Health cooldowns are off in its configuration, so the fallback tests do not depend on order. They run in a fourth project, a phone, besides the three browsers. In WebKit the keyboard tests and the skip link are skipped, because Safari moves focus with Tab only to fields unless the user changes a setting.
- `npm run build` extracts the messages first, so a new string never ships as its message id. CI checks that the catalogues and the route tree are committed.
- The size budgets are measured Brotli compressed, as the gateway serves the files. On the last build the first page script is 127.5 kB, Speak 3.8 kB, Listen 22.5 kB, the styles 8.5 kB and the Latin fonts 117.3 kB.
- `@testing-library/user-event` was added for the component tests.
- The embedded files add 1.76 MB to the release binary on Linux x86_64 (11.74 MB with `web-ui`, 9.98 MB without), over the 1.5 MB of the milestone plan. The three sample clips are 0.41 MB of it, the fonts 0.35 MB and the Brotli copies 0.22 MB. The budget is now 2 MB; a smaller format for the sample clips would bring it back under 1.5 MB.

**Goal:** `speakmux serve` serves the web app at `/`. Its first two pages, Speak and Listen, try voices and transcription with up to three services side by side, on the public API that exists today. Everything later stages build on is in place: design tokens, themes, fonts, building blocks, the shell, routing, translation, the embedded files with their security headers, and tests in three browsers against the real binary.

**Architecture:** `web/` gains Tailwind 4 over the tokens of the design, React Aria Components under `src/ui/`, TanStack Router (file routes in `src/pages/`) and TanStack Query, Lingui, and a typed client of the public API. `speakmux-server` gains a `web` module, behind the feature `web-ui`, that serves the files built into `web/dist` with security headers and falls back to `index.html`, and a check of the `Host` and the browser's `Sec-Fetch-Site` while authentication is off. `xtask` gains `web`, which builds the web app.

**Tech Stack:** as the milestone 4 plan lists, for the web app; memory-serve or rust-embed for the embedded files.

**Spec:** the [milestone 4 plan](2026-12-19-m4-web-app-and-admin-api.md), [decision record 0009](../adr/0009-web-app-and-admin-api.md), and the Speak, Listen and Building blocks pages of the design mockup in `docs/frontend-design/`.

**Depends on:** decision record 0009 accepted. The public API of milestone 2c, which `main` has.

## Global Constraints

Every rule of the milestone 4 plan, sections "Global Constraints" and "Review Focus", applies. In addition:

- The page asks the public API only: `GET /v1/models`, `GET /v1/audio/voices`, `POST /v1/audio/speech`, `POST /v1/audio/transcriptions`, `GET /health`. It reads the routing headers of decision record 0006 (`X-Speakmux-Provider`, `X-Speakmux-Model`, `X-Speakmux-Latency-Ms`, `X-Speakmux-Attempts`, `X-Speakmux-Ignored`), which the gateway already sends.
- A gateway key typed into the page lives in a React state of the tab. It is never written to `localStorage`, `sessionStorage`, a cookie, the URL or a log, and it is sent only to the gateway's own origin.
- Without `web/dist`, or without the feature, `cargo build` works and `/` answers a short page that says how to build the web app.

## Review Focus

1. No gateway key is stored or sent anywhere but the `Authorization` header of a request to the same origin.
2. Every page passes axe in light and dark, at phone and desktop sizes, and both journeys work with the keyboard alone.
3. With authentication off, a request whose `Host` is not a loopback name or address, or a browser request marked `Sec-Fetch-Site: cross-site`, is refused on every path but `/health`.
4. The page's answers carry the security headers of the milestone 4 plan, and the page breaks none of them.
5. Hindi and Gujarati text shows in its own script with its `lang` set.

### Task 1: Tokens, themes and fonts

**Files:** `web/src/styles/`, `web/public/theme-init.js`, `web/src/app/theme.ts`

- [ ] Tokens of the mockup in `tokens.css`, light and dark, Auto through `prefers-color-scheme`; Tailwind's `@theme` over them.
- [ ] Fonts from Fontsource, self-hosted; Noto Sans Devanagari and Gujarati by `unicode-range`.
- [ ] `theme-init.js` applies the saved theme before the first paint; the theme switch saves Light, Dark or Auto.
- [ ] Tests: text and shape contrast of every pair in both themes; the theme switch; Auto follows the device.

### Task 2: Building blocks

**Files:** `web/src/ui/`, `web/.storybook/`

- [ ] Button, IconButton, Field (text, text area, select), Switch, SegmentedControl, Badge, ServiceBadge, Spinner, Skeleton, Toast, Tooltip, Dialog, Disclosure, EmptyState, Notice, CodeBlock, Waveform, on React Aria Components where one fits.
- [ ] A story for each state; the Storybook accessibility add-on runs on every story.
- [ ] Component tests by role and label.

### Task 3: Shell, routing and translation

**Files:** `web/src/app/`, `web/src/pages/`, `web/src/i18n/`, `web/lingui.config.ts`

- [ ] File routes in `src/pages`: Home, Speak, Listen; a not-found page.
- [ ] Sidebar on desktop, icon rail on tablet, top bar and bottom tab bar on phone; skip link; focus to the heading after navigation; an error boundary per page; a banner while the gateway does not answer `/health`.
- [ ] Lingui with the native macro transform of its Vite plugin; English and a pseudo-locale; `Intl` for numbers and times.

### Task 4: The public API client and the gateway key

**Files:** `web/src/api/`

- [ ] Types for the answers of the five endpoints, the OpenAI error shape and the routing headers.
- [ ] A client that adds the key when there is one and turns every failure into one error type with the gateway's code and message.
- [ ] A key prompt shown when an answer is 401 `invalid_api_key`; the key is held in memory only.

### Task 5: Speak

**Files:** `web/src/features/speak/`, `web/src/pages/speak.tsx`

- [ ] Text with samples in English, Hindi and Gujarati; up to three choices of model and voice from the models and voices lists; More options for format, speed and language.
- [ ] One request per choice, in parallel; each result with a player, the time taken, the audio length, which service and model answered, skipped attempts, ignored fields and a download.
- [ ] Every state of the milestone 4 plan.

### Task 6: Listen

**Files:** `web/src/features/listen/`, `web/src/audio/`, `web/src/pages/listen.tsx`

- [ ] Record from the microphone to 16 kHz mono WAV with an AudioWorklet, or choose a file.
- [ ] Up to three speech-to-text models; each result with the transcript, the language, the time taken, which service answered and copy.
- [ ] The reference text and word error rate per result.
- [ ] Microphone states: asking, refused, not available, recording with a timer.

### Task 7: Serving the page

**Files:** `crates/speakmux-server/src/web/`, `crates/speakmux-server/Cargo.toml`, `crates/speakmux/Cargo.toml`, `xtask/src/web.rs`

- [ ] The feature `web-ui`, on by default for the binary; the embedded files, compressed, with `ETag`s; `index.html` never cached, hashed files cached for a year.
- [ ] Every `GET` of a path that is not `/v1/...` or `/health` and is not a file answers `index.html`.
- [ ] The security headers on every answer of the page.
- [ ] `cargo xtask web` runs `npm ci` and `npm run build` in `web/`.

### Task 8: Host and browser checks while authentication is off

**Files:** `crates/speakmux-server/src/` (a layer before routing)

- [ ] While `[server.auth] enabled = false`, refuse a request whose `Host` is not `localhost`, a name under `.localhost`, or a loopback address, with any port; and a request whose `Sec-Fetch-Site` is `cross-site`. `/health` is exempt. The answer is 403 in the OpenAI error shape with a new code, `forbidden_host`.
- [ ] Tests for a rebinding `Host`, a cross-site browser request, and the names that must keep working.
- [ ] `docs/api.md` and its table test gain the code.

### Task 9: End to end, CI and docs

**Files:** `web/e2e/`, `web/playwright.config.ts`, `.github/workflows/ci.yml`, `web/README.md`

- [ ] Playwright starts the binary with the web app embedded and a configuration whose providers replay recordings, so no key is needed.
- [ ] Journeys: speak a sample text with two choices; transcribe the sample clip with two choices; both with the keyboard alone, at phone size and in dark; axe on every page visited.
- [ ] Visual tests of every page and of the building blocks, light and dark, phone and desktop, in the pinned Playwright container.
- [ ] CI: knip, the bundle budget, Storybook tests, and a `web-e2e` job.
- [ ] `web/README.md` and the README's quick start say how to open the page.
