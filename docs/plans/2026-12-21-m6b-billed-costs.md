# speakmux Stage 6b (Billed costs from Deepgram and OpenAI, and price overrides) Plan

**Goal:** at the owner's request of 2026-12-21, show what a provider actually billed next to
speakmux's estimate, where the provider's API says so, and let the owner correct any model's
price by hand. Of the services speakmux reaches, only two give billed costs through an API, read
on 2026-12-21:

- **Deepgram:** `GET /v1/projects/{project_id}/requests/{request_id}` gives one request's billed
  cost in `response.details.usd`, for up to 90 days. A key needs `usage:read`, which the Member,
  Admin and Owner roles all have. A request reads as pending until Deepgram has recorded it; the
  page gives no delay.
- **OpenAI:** `GET /v1/organization/costs` gives billed cost in daily buckets only, grouped by
  project, API key or line item. It needs an admin key, separate from the keys that make requests.

Groq, the Gemini API and Gnani show spend only in their own consoles, so their costs stay
estimates. This stage builds on `gnani-and-dated-prices` (stage 6a).

## Decisions

### 1. Where the work goes **(owner)**
- **Suggested:** a new branch, `billed-costs`, off `gnani-and-dated-prices`; its pull request is
  opened once #24 is merged, so each review stays small.
- Or: more commits on `gnani-and-dated-prices`, in #24.

### 2. When speakmux asks Deepgram for a request's cost **(owner)**
- **Suggested:** two minutes after the answer, then again at 10 and 30 minutes while it is
  pending, then never. One look-up per request, made in the background, never delaying an answer.
  Deepgram's request id comes back with every answer (`metadata.request_id` for a transcription,
  the `dg-request-id` header for speech).
- Or: once an hour, for every Deepgram request of the last day still without a billed cost.

### 3. Which Deepgram key reads the cost **(owner)**
- **Suggested:** the key that made the request; its project comes from `GET /v1/projects`, as
  the key test already reads. The key test also says whether the key may read usage. A key
  without `usage:read` keeps its estimates, and Services says why.
- Or: a separate key for billing in the configuration.

### 4. OpenAI's daily cost **(owner)**
- **Suggested:** an optional admin key in a new `[billing.openai]` table, as a secret, never a
  plain value; read once an hour for the last 7 days, filtered to the OpenAI projects the owner
  lists and to audio line items. Usage shows it by day beside the estimates of OpenAI requests.
  It cannot be matched to single requests, so Activity keeps the estimate.
- Or: leave OpenAI out of this stage and do Deepgram only.

### 5. What the page shows **(owner)**
- **Suggested:** each Deepgram request on Activity shows "Billed $X" once known, beside the
  estimate; Usage totals use the billed cost where known and the estimate elsewhere, and say how
  much of the total is billed. The CSV gets a `billed_usd` column.
- Or: show billed costs on Activity only and keep Usage on estimates.

### 6. Price overrides **(owner)**
- **Suggested:** a `[prices]` table in the settings file, one entry per `service/model`, with the
  same fields as a manifest price (unit, amount, token rates, minimum, add-on). It replaces the
  manifest's price for requests from then on and is marked "your price" on Activity. Changed in
  the file only in this stage.
- Or: the same, also editable on Usage with Undo (larger).

### 7. Smaller choices, decided here
- Store migration 7 adds `billed_usd`, `billed_at` and the provider's request id (kept only for
  Deepgram, deleted with the row). Old rows keep what they have.
- A billed cost never replaces the estimate in the row; both are kept.
- Recordings of the cost look-up keep no project id, request id or key id.

## Tasks (after the owner's yes)
1. Decision record 0011.
2. `[prices]` overrides: config, validation, `check-config` report, docs.
3. Deepgram: request ids kept, the background look-up, the key test's usage check, recordings.
4. OpenAI: `[billing.openai]`, the hourly read, the daily table, its tests against written answers.
5. Store, admin API, the page (Activity, Usage, CSV), page and browser tests, pictures.
6. Live tests for the owner's PC: Deepgram cost of one request, OpenAI costs of 7 days.
7. Docs: configuration, dashboard, provider pages, design section 5.8 and 9.

## Outcome: what differs from the plan

- The owner chose all six suggested picks, then, on learning that speakmux has
  no OpenAI kind, chose to read OpenAI's daily costs with an OpenAI adapter
  instead (decision 4). This stage is Deepgram and `[prices]`.
- The calls are kept in a table of their own, `billed_calls`, not as columns of
  `requests`, because a text spoken in pieces makes one call per piece.
- `[billing]` holds `deepgram` only.
- A `[prices]` price has no `source`, and its `as_of` is required.
- The bill is read with the provider built for the key in the state that
  serves now, not with a key read again from the secrets file, so a test can
  give a fake provider and a reload changes nothing for the reading.
- Record [0011](../adr/0011-billed-costs-and-prices.md) gives the rules.
