# Stage 4c: the usage log, prices, Activity and Usage

**Goal:** The gateway remembers each speech request, without its text or audio, and the web page shows them: **Activity** lists requests with what was tried, and **Usage** sums them by service, model and day with an estimated cost. Speak and Listen show the estimated cost of each result.

**Parent plan:** [2026-12-19-m4-web-app-and-admin-api.md](2026-12-19-m4-web-app-and-admin-api.md), stage 4c (Tasks 4c.1 to 4c.3) and Review Focus 6. Built on stage 4b.

## Smaller choices, decided here

1. **What is logged:** every request to `POST /v1/audio/transcriptions` and `POST /v1/audio/speech`, and to their two playground paths, once it has a model, whatever its outcome. A request refused before its model is read (a body that cannot be read, a wrong gateway key) is not logged: it named no route and costs nothing. The lists of models and voices are not logged.
2. **What a row holds:** the time; the source (`app` or `playground`); the side; the model as the request named it, or the hidden-model note of the log when it may be a key; the route when the model is a chain; the service and model that answered; the outcome (`ok` or the error code) and the HTTP status; the time taken; the audio seconds (speech to text) or characters (text to speech); the language when the request or the answer names one; and the estimated cost with the date of its price. One row per attempt, with its target, outcome, time and the provider's status. Never the text, the audio, the prompt, the voice, a key or a header. The access key of the request joins in stage 4e, which adds access keys.
3. **Audio seconds:** the duration the provider reports, else the length of a WAV upload read from its header, else none. A request whose length is not known has no cost.
4. **Cost:** only the attempt that answered is priced, at the price of its model in the manifest of its provider's kind: audio hours or millions of characters times the price. Failed attempts are not priced. A minimum billed length per request, where a provider has one, is not modelled, so the page calls the cost an estimate, "prices as of" the oldest price date it used. A model with no price, such as every `openai_compatible` model, has no cost, and the page says so instead of showing zero.
5. **Never slowing a request:** the request hands its row to a queue of 1 024 rows and goes on. When the queue is full the row is dropped and counted; Usage shows the count since the start. One writer takes up to 256 rows or one second's worth, whichever comes first, and writes them in one transaction on a blocking thread.
6. **Keeping it small:** `[usage] enabled` (default `true`) and `retention_days` (default 90, from 1 to 3 650). Rows older than that are removed at the start and then once an hour.
7. **Paging:** Activity pages by a cursor, the id of the last row shown, newest first, 50 rows a page. Ranges are given in seconds since 1970; the page offers the last 24 hours, 7 days and 30 days.
8. **CSV:** one line per request, the columns of the row, from the range. A cell that starts with `=`, `+`, `-` or `@` gets a leading `'`, so a spreadsheet does not run it as a formula.
9. **The cost on Speak and Listen:** the playground's answers carry `X-Speakmux-Cost-Usd` and `X-Speakmux-Price-As-Of` when a price is known. The public API's answers do not change.
10. **A price's source:** each price in a manifest gains `source`, the address of the page it was read from. `check-manifests` refuses a price without `amount`, `unit`, `as_of` and `source`.

## Tasks

1. `[usage]` in the configuration, `check-config` and docs/configuration.md.
2. Migration 2 of the store: `requests` and `attempts`, with writes in batches, retention, the Activity page query, the Usage sums and the CSV rows.
3. Prices: `source` on each price, checked by `check-manifests`; the registry gives a model's price.
4. The usage queue and writer in the server; the row built where a speech request ends; the cost headers on the playground.
5. `GET /admin/api/activity`, `/activity/{id}`, `/usage` and `/usage.csv`, in the OpenAPI file.
6. Pages: Activity (filters, Show more, the attempts of one request) and Usage (totals, by service, by model, by day with "Show as table", CSV), today's numbers on Home, the cost on Speak and Listen.
7. Tests at each level, browser journeys and screenshots, docs and changelog.
