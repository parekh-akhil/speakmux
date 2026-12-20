# Stage 4f: release quality

**Goal:** The web page meets the rules milestone 4 set for every stage, checked by machines where a machine can check them: accessibility, translation, speed and size, and the licences of what it ships. The page has a user guide with pictures that the tests take. What only a person can check, the screen readers and the live run with real services, has a checklist for the owner.

**Parent plan:** [2026-12-19-m4-web-app-and-admin-api.md](2026-12-19-m4-web-app-and-admin-api.md), stage 4f (Tasks 4f.1 to 4f.5), and what stage 4a left: Lighthouse CI, the licence check of npm packages, and smaller sample clips. Built on stage 4e.

## Smaller choices, decided here

1. **Lighthouse** runs in the `web-e2e` job against the release binary, in the Playwright image's Chromium, with the desktop settings (`lighthouse` as a development package, driven from a Playwright test, `e2e/lighthouse.ts`). The browser signs in first and Lighthouse measures in the same profile, so the admin pages are measured as an admin sees them; a page that shows the sign-in page instead fails. It fails below 0.95 in performance, accessibility and best practices, and on a Largest Contentful Paint over 1.5 s, a Cumulative Layout Shift over 0.05 or a Total Blocking Time over 200 ms, which stands in for Interaction to Next Paint in a run with no person.
2. **The licence check of npm packages** is a script of the repository, with no new package: the build writes the list of packages its files were made from (`node_modules/.speakmux/shipped.json`), and the script reads each package's licence, against the same allow list as `deny.toml`. Development tools are not shipped, so they are not checked.
3. **The sample clips** keep their format, 16 kHz mono WAV, so that every service and a server without a decoder take them. The silence at their ends is cut to a quarter of a second: what is spoken does not change.
4. **The pseudo language:** `localStorage["speakmux.language"] = "pseudo"` shows the page in it. A browser test visits every page in it at 390 pixels and checks that every text the page wrote is translated, that nothing scrolls sideways, and axe. Text the admin typed or can edit, and code, are left out.
5. **Reflow:** a browser test opens every page at 320 pixels wide, and at 1280 pixels with the text at 200 %, and checks that nothing but a table or a block of code scrolls sideways. Text at 200 % in a 1280 pixel window lays out as a 640 pixel window, so the test opens every page at 640 too. A wide table scrolls inside an area the keyboard can reach.
6. **Screen readers:** NVDA with Firefox, VoiceOver with Safari on macOS and iOS, and TalkBack with Chrome need a person. `docs/dashboard.md` has the checklist and says which passes are done; until the owner runs them, it says they are not.
7. **The user guide** is `docs/dashboard.md`, with the pictures of the visual tests, which change only with the page.
8. **The live run** through the playground and the usage log is a Python script with the standard library only, next to the one of milestone 2, for the owner's computer: it signs in with the admin password, speaks and transcribes through each route, and checks that Activity and Usage name the service and a cost. It never runs in CI.

## Tasks

1. Smaller sample clips.
2. The licence check of npm packages, in the `web` job.
3. The pseudo language from `localStorage`, and the browser test of every page in it.
4. The reflow test.
5. Lighthouse CI, with the numbers in the pull request.
6. `docs/dashboard.md`: the guide, the accessibility statement and the screen-reader checklist; the budgets as measured.
7. The live-run script and its checklist.
8. The full check run.
