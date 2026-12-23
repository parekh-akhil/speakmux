# 0011. What providers billed, and prices of the owner's own

## Status

Accepted, 2026-12-21.

This record adds to [record 0010](0010-gnani-and-prices.md): a price may come
from the settings as well as from a manifest (point 5), and the usage log keeps
what a provider billed beside the estimate (points 1 to 4). The rest of records
0002 to 0010 stands. The plan that builds this record is
[stage 6b](../plans/2026-12-21-m6b-billed-costs.md).

## Context

The usage log estimates each request from published prices. An estimate can
be off: a discount, a plan, a rounding rule or a price change the manifest has
not caught. The owner asked for costs read from the providers themselves. Of
the services speakmux reaches, read on 2026-12-21:

- Deepgram reports the cost of each request:
  `GET /v1/projects/{project}/requests/{id}` gives `response.details.usd`. A
  key needs the `usage:read` scope, which the Member role and above have. The
  log is kept for 90 days, and a request reads as pending until it is
  recorded; Deepgram gives no delay.
- OpenAI reports costs by day only, through `GET /v1/organization/costs`, with
  an admin key apart from the keys that make requests. speakmux has no OpenAI
  kind yet: OpenAI is reached only as an `openai_compatible` entry, which has
  no price.
- Groq, the Gemini API and Gnani show spending only in their own consoles.

## Decision

### 1. Each call keeps the id its provider gave it

A transcript and a speech answer carry `provider_requests`: the ids the
provider gave the calls that made them, one per piece of a text spoken in
pieces. The Deepgram adapter reads `metadata.request_id` of a transcription
and the `dg-request-id` header of any answer. The other adapters give none. An
id is kept only when it is 1 to 128 ASCII letters, digits and `-`.

### 2. The bill is read later, with the key that made the call

The provider traits gain `billed_cost(id)`, which answers `None` for a provider
without such a call. The usage log keeps each call of a request whose kind
bills per call (`deepgram`) with the provider entry, the place of the key in
the entry and the key's reference (`env:NAME`), never the key. Every 30
seconds the gateway reads the calls that are due, at most 50, with the
provider built for the same key in the state that serves now. A call is read
2, 10 and 30 minutes after its request ended; while the provider has not
recorded it, it is read again, and after the third reading its bill is
unknown. A key that is no longer at its place, or that the provider refuses
(401 or 403), gives up at once; the refusal is noted on the key, and Services
says so. A reading takes at most 20 seconds and never slows a request.

### 3. The bill sits beside the estimate

A request's bill is the sum of its calls, set once every call is billed; one
unknown call leaves it unknown. The estimate stays. Usage sums the bill where
it is known and the estimate elsewhere (`spent_usd`), and says how much was
billed. The CSV export gains `price_from`, `billed_usd` and `billed`.

### 4. `[billing]` turns the reading off

`[billing] deepgram = true` by default. The reading needs the usage log.

### 5. `[prices]`: the owner's own prices

A table for each `"<entry>/<model>"` replaces the manifest's price of that
model, on both sides, from the next request on, or gives a price to a model
with none, such as one of an `openai_compatible` server. It has the fields of
a manifest price but `source`, and needs `as_of`. A logged request keeps
whose price it was estimated from (`price_from`: `manifest` or `settings`),
and Activity marks the owner's.

### 6. OpenAI's daily costs come with an OpenAI adapter

With no OpenAI kind, a daily cost would have no estimate to sit beside and
could not tell speakmux's requests from others. The owner chose on 2026-12-21
to read it as part of an OpenAI adapter.

## Consequences

- The store's tables reach version 7: `requests` gains `price_from`,
  `billed_usd` and `billed`, `keys` gains `billing`, and `billed_calls` holds
  the calls, removed with their request.
- A Deepgram request shows its bill a few minutes after it ended, not at once.
- The readings are made with the owner's key and cost nothing.
- A provider that reports a bill per call is added by implementing
  `billed_cost` and naming its kind in `registry::bills_per_call`.
