# Stage 4g: voices, languages, Deepgram and Gemini on the page

**Parent plan:** [2026-12-19-m4-web-app-and-admin-api.md](2026-12-19-m4-web-app-and-admin-api.md). It says the web app depends on pull requests 10 (voices and languages) and 11 (Deepgram and Gemini). Stages 4a to 4f were built on `main` without them, so the page does not show voices, languages or the two new services yet. This stage brings them in. Built on stage 4f.

**Goal:** what the approved design shows and the gateway now does, on the page: named voices and their display names, the language settings, Deepgram and Gemini as services, and their voices, formats and prices in Speak, Listen and Usage. No new gateway behaviour: every setting here already exists in `config.toml` once pull requests 10 and 11 are in.

## Where the branch sits, and the merge

Today the history has two sides that meet nowhere:

```
main ── #10 (voices and languages) ── #11 (Deepgram and Gemini)
main ── #13 4a ── #14 4b ── #15 4c ── #16 4d ── #17 4e ── #18 4f
```

A trial merge of #11's branch (which holds #10) into the 4f branch, made and thrown away, clashes in 28 files: the configuration code (`raw`, `types`, `names`, `load`, `mod`, `error`), the routing chain, the server's start, log, speech and transcription handlers, the `check-config` report, `Cargo.lock`, `PROVIDERS.md`, and the docs.

The branch `claude/m4g-voices-and-services` starts at the 4f tip, and its first commit is that merge, resolved once and on its own, before any new work. Its pull request goes into the 4f branch, as the stages before it.

## Choices for the owner

1. **Land the web stack first, then this stage, which carries #10 and #11.** Order: #12, then #13 to #18, then this stage's pull request. Each merges with no conflict, because each is built on the one before and the clash is settled here. Once it is in, #10 shows as merged by itself (its commits are on `main`), and #11, whose base is the #10 branch, is closed as included. *Suggested.* The other way, #10 and #11 first, needs `main` merged into the 4a branch and then carried up through 4b to 4f: six pushes to open pull requests, each re-running its checks.
2. **The live runs of #11 come before this stage is merged**, on the #11 branch, as its live-run sheet says, because merging this stage puts Deepgram and Gemini on `main`. The #10 live run has passed. *Suggested.*
3. **How the merge is resolved.** The stack's structure is kept (the secrets file, live reload, the store, the usage log, access keys), and the behaviour of #10 and #11 is carried into it unchanged: every test of both sides passes, and none is removed or loosened. A clash that needs a choice of behaviour, not of layout, stops the merge and comes to the owner. *Suggested.*
4. **Voices on Routes, as the design's "Routes and voices" page.** A Voices section lists each alias with the voice it stands for on each service. An alias can be added, renamed, given a display name and removed, with the checked, undoable save of stage 4d. A speech route gets its default voice and default language there too. *Suggested.*
5. **Display names for voices**, as routes and services have, shown everywhere the alias is ("Hannah, from Groq"). This adds one optional table to the configuration. *Suggested.* As built, they live in `[voices.display_names]`, by alias name, and not as a `display_name` key of the alias's own table, because every key of that table is a provider entry.
6. **The language settings on Routes:** the two switches of `[language]` ("Find the language from the text", "Only use services that say they handle the language"), as the design draws them. The routes for each language (`[chains.<name>.languages]`) and `[language.scripts]` are shown, read-only, with a note that they are changed in the file. *Suggested:* editing those two waits for someone who needs it.
7. **Deepgram and Gemini as services.** They appear in **Add a service** with their models, and **Test the key** makes each service's cheapest call that costs nothing (its list of models). Deepgram's key terms (an extra charge per minute) stay in the file. *Suggested.*
8. **Speak and Listen.** Speak lists aliases first, then each service's own voices with their languages; offers MP3 and FLAC only where the service makes them; and says which language was found in the text. Listen offers the new services' models. *Suggested.*
9. **Prices.** Deepgram's prices already have a unit the cost estimate reads; they gain the `source` that priced models have on this branch, from Deepgram's pricing page, checked again on the day. Gemini stays without a price, because Google prices speech per audio token, a unit planned for milestone 5; Usage says "no price listed" for it. *Suggested.*
10. **Tests without keys.** The fake provider of the browser tests learns the Deepgram and Gemini request formats, enough for one journey each. The live run of the page, `scripts/e2e/dashboard.py`, already goes through every route, so it covers the new services on the owner's computer. *Suggested.*

## Tasks

1. The merge of #11's branch, resolved; every check passes before anything else.
2. Admin API: voices, aliases and language settings in what Routes reads; changes to add, rename, name and remove an alias, set a route's default voice and default language, and switch `[language] detect` and `enforce`; `display_name` on aliases.
3. Key tests for Deepgram and Gemini; Deepgram's price sources.
4. Pages: Voices and language on Routes; the new services on Services; voices, formats and the found language on Speak; models on Listen.
5. Tests: Rust for every change and refusal, page tests, a browser journey per new service against the fake provider, axe, the pictures retaken, Lighthouse.
6. Docs: `docs/dashboard.md`, `docs/api.md`, `docs/configuration.md` for `display_name`, `CHANGELOG.md`.
7. The full check run, then a report, and the push and pull request only on the owner's word.

## Not in this stage

Editing the routes for each language and `[language.scripts]` (choice 6); Gemini prices (choice 9); Deepgram key terms on the page (choice 7); translations into Hindi and Gujarati.
