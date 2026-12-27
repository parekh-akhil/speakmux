# speakmux web

The web page of speakmux: a place to try the gateway by hand, see what it did, and change its settings.
The gateway serves it at its own address, so opening `http://127.0.0.1:8080` in a browser shows it.
It asks for the admin password first. Its pages: **Home**, **Speak** (text to speech), **Listen**
(speech to text), **Activity** (each request kept), **Usage** (the sums and estimated costs),
**Services** and **Routes** (added to and changed without a restart, with Undo), **Access keys**
(a key for each app, shown once), and **Health check**.

[The guide to the page](../docs/dashboard.md) shows each page and says what it does.
[Decision record 0009](../docs/adr/0009-web-app-and-admin-api.md) explains the choices, and
[the milestone 4 plan](../docs/plans/2026-12-19-m4-web-app-and-admin-api.md) lists what comes next.

## Requirements

Node.js `^22.22.2`, `^24.15.0` or `>=26.0.0` (the `engines` field in `package.json`), and npm.
CI runs Node 22, the lowest supported major version.

## Build it into the gateway

From the root of the repository:

```sh
cargo xtask web  # npm ci and npm run build, into web/dist
# embeds web/dist when it is built
cargo run -p speakmux -- serve --config config.toml
```

The feature `web-ui` of the `speakmux` crate, on by default, embeds `web/dist` in the binary. A
binary built before `web/dist` exists serves a short page that says how to build it. The API works
either way.

## Work on it

```sh
npm ci
npm run dev
```

The dev server sends `/v1`, `/admin/api` and `/health` to a gateway at `http://127.0.0.1:8080`, or at the address
in `SPEAKMUX_URL`. The page signs in to that gateway with its admin password, the same as when the
gateway serves it; the session cookie is the gateway's.

The page talks to the admin API, described in `src/api/openapi.json`. After a change to the API, run
`cargo xtask gen-api` at the root, then `npm run gen:api` here, which writes the types in
`src/api/admin.d.ts`.

## Scripts

| Script                    | What it does                                                             |
| ------------------------- | ------------------------------------------------------------------------ |
| `npm run dev`             | Start the Vite dev server                                                |
| `npm run build`           | Extract messages, type-check, then build to `dist`, with Brotli copies   |
| `npm run lint`            | ESLint, with zero warnings allowed                                       |
| `npm run format:check`    | Check formatting with Prettier                                           |
| `npm run format`          | Format all files with Prettier                                           |
| `npm run typecheck`       | Run the TypeScript compiler without emitting files                       |
| `npm test`                | Run the Vitest suite once                                                |
| `npm run knip`            | Find unused files, exports and dependencies                              |
| `npm run size`            | Check the size budgets in `.size-limit.json` (run after `build`)         |
| `npm run extract`         | Update the message catalogues in `src/i18n/locales`                      |
| `npm run storybook`       | Show the building blocks on their own, in light, dark and pseudo text    |
| `npm run build-storybook` | Build Storybook to `storybook-static`                                    |
| `npm run test:e2e`        | Playwright in Chromium, Firefox, WebKit and a phone, against the gateway |
| `npm run test:visual`     | Compare screenshots with `e2e/__screenshots__`                           |
| `npm run test:stories`    | Run axe on every Storybook story in light and dark                       |
| `npm run test:lighthouse` | Lighthouse on every page, signed in, against the budgets                 |
| `npm run licences`        | Check the licence of every package the built page ships (after `build`)  |

Every change must pass `lint`, `format:check`, `typecheck`, `test`, `knip`, `build`, `size` and
`licences`, and
must leave the message catalogues and `src/routeTree.gen.ts` as the build writes them. CI checks all
of these, then runs the end-to-end tests.

## Layout

| Folder         | What it holds                                                                    |
| -------------- | -------------------------------------------------------------------------------- |
| `src/pages`    | One file per address, read by TanStack Router; `src/routeTree.gen.ts` is written |
| `src/app`      | The frame of every page: menu, theme, providers, error pages                     |
| `src/features` | What each page does, with its own parts                                          |
| `src/ui`       | The building blocks, on React Aria Components, each with its stories             |
| `src/api`      | Calls to the gateway, their types, and the TanStack Query hooks                  |
| `src/audio`    | Recording in the browser, WAV files and word error rate                          |
| `src/i18n`     | Lingui setup, catalogues and number, time and language formats                   |
| `src/styles`   | The colour, type, shadow and motion tokens, and Tailwind's theme over them       |
| `e2e`          | Playwright tests, the fake provider and the gateway settings they use            |
| `e2e-stories`  | The axe check of every Storybook story                                           |
| `public`       | Files served as they are: the theme script, the recorder worklet, sample clips   |

## How it is built

- **Accessible by default.** Every control comes from React Aria Components, so keyboard use, focus
  and screen reader names are handled the same way everywhere. Each page and each story is checked
  with axe for WCAG 2.2 A and AA, in light and dark. Colour pairs are checked for contrast in a unit
  test. Focus moves to the heading of a new page, and a skip link leads past the menu.
- **Safe to serve.** The gateway sends a strict Content Security Policy with no inline script; the
  only inline style allowed is React Aria's one rule, by its hash. The page sets no
  `dangerouslySetInnerHTML`, and ESLint forbids it and `eval`. The page holds no secret: it is
  signed in by an `HttpOnly`, `SameSite=Strict` cookie that its script cannot read, and every change
  it asks for carries a header that a page of another site cannot set. An end-to-end test fails on
  any console error or blocked resource.
- **Fast.** Each page is its own chunk, loaded when it is opened. The first page script is held under
  150 kB and each page under 60 kB, Brotli compressed. Fonts are self-hosted, only the subsets used
  (Latin, Devanagari, Gujarati), and assets are cached for a year by their hashed names.
- **Every language the gateway speaks.** All text goes through Lingui. `npm run storybook` has a
  pseudo language that shows any text left out. Text in Hindi and Gujarati gets its `lang` and the
  right font and line height.
- **Light, dark or the system's.** The choice is applied before the page paints, so it never
  flashes. Motion follows the system setting to reduce it.

## End-to-end tests

The tests run the real gateway binary, with this page built in, in front of a small fake provider
(`e2e/fake-provider.mjs`), so no test needs a key or calls a real service. Each run starts the
gateway with a fresh store (`e2e/speakmux.db`, not committed) and a known admin password, set with
`speakmux admin reset-password`; the project `admin-session` signs in once and the other tests start
from its cookie. The tests that change settings run in Chromium only, against a second gateway on
port 18082 that runs from a copy of the settings in `e2e/settings/` (not committed), so no other
test sees their changes. A third gateway on port 18083 runs `e2e/services.toml`, whose Deepgram and
Gemini entries are sent to the fake provider; only a binary built with the `fake-addresses` feature
lets those two kinds take a `base_url`, and no release is built with it. Build both first:

```sh
npm run build
cargo build --release -p speakmux --features fake-addresses   # at the root
npm run test:e2e
```

Screenshots depend on the browser and its fonts, so CI runs Playwright in its own image. Run them the
same way to compare with, or to update, the committed screenshots:

```sh
docker run --rm --network host -v "$PWD/..:$PWD/.." -w "$PWD" \
  mcr.microsoft.com/playwright:v1.66.1-noble npx playwright test --project visual
```

Add `--update-snapshots` to write new ones, and look at each changed picture before you commit it.
