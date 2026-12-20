# speakmux frontend design mockup

A clickable mockup of the speakmux web page. It covers the playground
(Speak and Listen), the dashboard (Activity and Usage) and the setup
screens (Services, Routes and voices, Health check). The goal is a page that
someone with no technical background can use without help.

This is a design proposal, not the `web/` app. Nothing here talks to a
gateway, and every number, key, time and request is sample data.

## How to open it

Open [`index.html`](index.html) in a browser. No build step and no server are
needed; the pages load fonts from Google Fonts and otherwise work offline.

- Use the Light, Dark and Auto switch in the menu to change the theme. Auto
  follows the device setting.
- Resize the window to see the layouts: below 1100 px the menu becomes a rail
  of icons, and below 760 px the page switches to the phone layout with a
  bottom tab bar and tables shown as cards.
- Buttons work: playing a voice, recording, paging through activity, adding a
  service, reordering a route and running the health check on a broken or a
  working settings file all show their loading, success and failure states.

| Page | File | What it is for |
| --- | --- | --- |
| Home | `home.html` | Is it running, what is left to set up, how to connect an app |
| Speak | `speak.html` | Text to speech playground |
| Listen | `listen.html` | Speech to text playground |
| Activity | `activity.html` | Requests over time, failures and why |
| Usage | `usage.html` | Usage and cost by service and by model |
| Services | `services.html` | Add and manage Groq, Gemini and Deepgram |
| Routes and voices | `routes.html` | Fallback order and voices |
| Health check | `health.html` | `check-config` problems with one fix each |
| Building blocks | `building-blocks.html` | Every element and state in one place |

Each page is a template plus a small component class. `runtime.js` renders the
template and re-renders it when the page's state changes. It exists only so
the mockup runs without the design tool it was made in.

## Principles: built for someone non-technical

- **Plain words.** No chain, target, alias or environment variable on screen.
  Chains are "routes", providers are "services", aliases are "voices", gateway
  keys are "access keys for your apps". The real names sit under "Technical
  detail" and "For developers".
- **Answer first.** Every page opens with one sentence that says how things
  are ("Your speech gateway is running"), then one main button.
- **Few choices at a time.** Speak shows three voices, not twelve. Format,
  speed, route and style wait under "More options". Adding a service is three
  small steps.
- **Recognition over recall.** People pick from lists and cards and never type
  a model name. Sample texts and a sample clip make the first try effortless.
- **Explain what happened.** Every result says which service answered, why
  one was skipped, and what to do next, if anything.
- **Safe to try.** Changes wait in a bar with Undo before anything restarts.
  Turning off a key has Undo. The health check shows a broken file as one fix,
  not a line number.
- **Visible progress.** Home shows setup as "3 of 4 done".
- **One colour for "next".** Every main button is the same blue, so the next
  step is always the blue one.

## How the Impeccable skill shaped it

[Impeccable](https://skills.sh/pbakaus/impeccable) is a design skill for AI
coding agents. It installs through its own command, so it was used as
reference only: its public pages on modes, commands and the design mistakes it
checks for. Nothing from it was installed or run.

- **Operate mode:** this is a tool, so frequent actions come first and
  decoration stays out of the way.
- **Clarify:** errors say what went wrong and what to do about it.
- **Harden:** empty, loading, recording, failed and broken-settings states are
  all drawn, not only the happy path.
- **Distill:** one main action per screen.
- **Onboard:** a setup checklist and samples get a first result fast.
- **Avoided from its list of common mistakes:** purple gradients, glow,
  cream-beige pages, cards inside cards, side-stripe borders, icon tiles above
  headings, a row of giant numbers as the dashboard (it leads with a sentence
  instead), pulsing dots, tiny grey text, and Inter.

## The look

- **Soft colour.** Each area has its own colour on its menu icon and page
  header, so people learn where they are: Home blue, Speak coral, Listen teal,
  Activity violet, Usage lime, Services green, Routes amber, Health pink.
  Inspired by phone health apps, Linear's calm spacing and Stripe's
  at-a-glance charts, without copying any of them.
- **Rounded shapes.** 24 px panel corners, pill buttons and chips, soft
  shadows instead of lines. Each service has a letter badge in its own colour
  (Groq orange, Gemini violet, Deepgram sky blue), so a route reads like a row
  of familiar faces.
- **Type.** Figtree for text, Gabarito for headings, JetBrains Mono for code.
- **Depth.** Three levels of layered shadow (panels; hover and menus; dialogs
  and toasts), a lit top edge on raised things, recessed wells for fields and
  switches, light gradients on buttons and badges, and layered circles in each
  page header. Dark mode uses deeper shadows and a faint light edge.
- **Motion.** Page sections ease in one after another, cards lift on hover,
  buttons press in, the waveform moves while speech plays, and charts grow
  from their base. Waits show a spinner, dots or a skeleton of what is coming.
  One easing curve, no bounce, and nothing moves when the device asks for
  reduced motion.
- **Screen sizes.** Tap targets are at least 44 px. On phones, main buttons go
  full width and page numbers fold into "Page 1 of 22".
- **Dark mode.** A deep navy page with lighter panels; each area keeps its
  colour.

## What the gateway needs before this can be built

Dashed "Needs..." chips on the screens point at these gaps.

1. An admin API (planned in [`docs/design.md`](../design.md)) to read and
   change services, keys, routes, voices and languages.
2. Saving settings from the page and reloading them. Today a change needs a
   restart.
3. Somewhere to keep keys (the planned secrets file). Keys are environment
   variables today, which non-technical people can't set.
4. A way to test a key when it is added.
5. Access keys made and turned off from the page, stored hashed as planned.
6. A usage log for Activity: each request, its attempts, time and outcome.
7. Prices with an "as of" date in each provider manifest, for cost estimates.
8. Live health: which service is resting and until when.
9. `check-config` results as data, not printed text.
10. Friendly display names for routes and voices; config names are lowercase
    codes.
11. An admin password on first run, and the gateway serving the page itself
    (it sends no CORS headers today).
12. In the browser: recording to 16 kHz WAV, and word error rate for the
    accuracy check.
13. Usage totals by service and by model from the usage log (requests,
    failures, minutes, characters, time taken and cost), plus a spreadsheet
    export.
