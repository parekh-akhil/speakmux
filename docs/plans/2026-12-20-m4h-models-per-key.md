# Stage 4h: the models each key can use

**Goal:** Testing a key also reads the models that key can use, from the service itself. The page then lets an admin choose a service's models and a route's targets from that list, and Health check points out a route whose key cannot use its model. Nothing is typed by hand that the service could have told us.

**Parent plan:** [2026-12-19-m4-web-app-and-admin-api.md](2026-12-19-m4-web-app-and-admin-api.md). Built on main after stage 4g.

## What exists now

- A key test makes one call that costs nothing and keeps only works, rejected, could not tell or not offered (`registry::test_key`, store table `keys`). For `groq` and `openai_compatible` that call is `GET {base_url}/models`, for Gemini `GET /v1beta/models`, for Deepgram `GET /v1/projects`. The answers are read for their status and then dropped.
- Services lists the models a service serves, from its manifest or from `stt_models` and `tts_models`. Routes can reorder steps and targets and flip switches. No page edit changes a service's model lists, adds a target, changes a target's model or adds a route: those are hand edits of `config.toml` today.
- Health check shows each target's state (available or resting) from the running chains. It knows nothing of what a key may use.

## Choices, decided

Akhil took the suggested choice of each on 2026-12-21. One change while building: the live tests of choice 8 save no recordings (see there).

## The choices

1. **What a test reads.** The same press of Test reads the list, with calls that cost nothing:
   - `groq`, `openai_compatible`: the answer of `GET {base_url}/models` it already makes (`data[].id`).
   - Gemini: the answer of `GET /v1beta/models` it already makes, every page (`pageSize`, `nextPageToken`), each `name` without its `models/` prefix.
   - Deepgram: `GET /v1/projects` as now, then `GET /v1/projects/{id}/models` for each project of the key (usually one). This lists the models that project can use, private ones included.
   A failed list call leaves the test result as it is and says the list could not be read.
2. **Which models the page shows.** For `deepgram`, `gemini` and `groq`, whose manifests list their models, the page shows the manifest's models, each marked "this key can use it" or "not offered to this key". Models the key offers that speakmux does not support (Groq's chat models, new Gemini models) are not shown, because the gateway would refuse them. For `openai_compatible`, which lists none of its own, the page shows the whole list and the admin says which side each model serves. Suggested.
3. **Gemini's limit.** Gemini returns the same list for every key, so it shows that a model exists, not that a free key still has quota for it today. The page says so beside Gemini's list. Deepgram's list is per project and Groq's per account, so theirs are real limits.
4. **Deepgram speech models.** Deepgram lists text to speech one voice at a time (`aura-2-thalia-en`). The page groups them under their model (`aura-2`), which is what routes name, and keeps the voice names for a later voice picker. Suggested; showing each voice now is the other way.
5. **Where the list is kept.** In the store, a new table beside `keys`: the key's reference, side, model and when it was read. A new Test replaces it; removing a key removes it. Keys are tested only when someone presses Test, never at start, so starting the gateway makes no calls. Suggested. The other way is to test every key once at start.
6. **Picking on the page.** New edits, each with Undo like the others:
   - Services: "Choose models" ticks the models a service serves, written as `stt_models` and `tts_models`.
   - Routes: "Add a target" to a step, and "Change model" on a target, each choosing a service, then a model that service serves, with models its key can use first and the others marked.
   Adding a whole new route stays a hand edit for now. Suggested; the other way adds "Add a route" too, which makes the stage about a third bigger.
7. **Health check.** A target whose key's last list does not have its model is flagged "This key can't use this model", with a button to change the model on Routes. A key never tested, or whose list could not be read, shows nothing new. Gemini targets are never flagged, because of choice 3. The same finding goes in the warnings of `GET /admin/api/problems`, never in its problems, so the gateway still starts.
8. **Tests.** The fake providers serve model lists for every kind, browser journeys cover choosing models, adding a target, changing a model and the Health check flag. Three new live tests read the lists from Groq, Gemini and Deepgram and check them; they save no recording, because Deepgram's addresses name the key's project and the replay tests use fake lists instead.
9. **Branch and pull request.** One stage, from main, one pull request into main. Push and the pull request each wait for Akhil's yes.

## Tasks

1. Provider adapters: `list_models` for each kind, beside `check_key`, with the calls of choice 1; Deepgram grouping of choice 4; replay tests on the fakes.
2. Registry: `test_key` returns the list with the result; the manifest filter of choice 2.
3. Store migration: the table of choice 5, written by a test, dropped with the key.
4. Admin API: the test answer and `GET /admin/api/services` carry each key's models and when they were read; new changes `service_models`, `add_target`, `target_model`; Health check and problems carry the flag of choice 7; the OpenAPI file and the generated types.
5. Pages: the list after Test, Choose models on Services, Add a target and Change model on Routes, the flag and its fix on Health check, the Gemini note.
6. Live tests for the three list calls (checks only, nothing saved), docs (`docs/dashboard.md`, `docs/api.md`, `docs/configuration.md`), changelog, screenshots.
