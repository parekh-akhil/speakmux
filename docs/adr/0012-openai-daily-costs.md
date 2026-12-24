# 0012. What OpenAI billed, by day

## Status

Accepted, 2026-12-21.

This record adds to [record 0011](0011-billed-costs-and-prices.md), whose
point 6 left OpenAI's costs to an OpenAI adapter. The rest of records 0002 to
0011 stands. The plan that builds this record is part two of
[stage 6c](../plans/2026-12-21-m6c-openai.md).

## Context

OpenAI reports what it billed only by day, through
`GET /v1/organization/costs`, read on 2026-12-21: it needs an admin key, apart
from the keys that make requests; it counts days in UTC; `bucket_width` is
`1d` only; `limit` is up to 180 days; an answer is paged with `next_page`.
Each day's results carry `amount.value` and `amount.currency`, and can be
grouped by `line_item` and `api_key_id`. The reference does not say how soon a
day's cost appears, nor how the line items of `gpt-transcribe` are named.

A day's cost cannot be matched to one request, so the per-request bill of
record 0011 does not fit it.

## Decision

### 1. An admin key of its own, in `[billing.openai]`

`admin_key` names the key as `env:NAME` or `secret:NAME`, never in the file,
and never the key that makes requests. Without the table nothing is read.
The key is never written to the log, the page or an error.

### 2. Only speech to text counts, and one key's costs when named

The reader groups by `line_item` and `api_key_id`, and counts a result in US
dollars whose line item or model names a transcription (`transcri`) or
`whisper`. With `api_key_id` (`key_` and 1 to 64 letters and digits), only
that key's results count; without it, the whole organization's speech to text
counts, and Usage says so.

### 3. Read every hour, the last seven days each time

The first reading is a minute after the start, then one an hour. Each reads
today in UTC and the six days before, so that a day OpenAI is still counting
is read again until it settles. A reading takes at most 60 seconds and never
slows a request. A refusal (401 or 403) is written to the log as OpenAI's
status, never with its text.

### 4. Kept by day, beside the day's estimates

The store's table `daily_bills` keeps `(kind, day, usd, read_at)`; a reading
of a day replaces the one before. Usage's `openai_billed` gives each day in
UTC that has a bill or a request: what OpenAI billed, the sum of the
estimates of the requests the `openai` entries answered, and how many there
were. Activity shows no billed amount for a single OpenAI request, and the
totals of Usage keep counting OpenAI's requests by their estimates.

## Consequences

- The store's tables reach version 9. A day is removed with the requests of
  the same age.
- The readings are made with the owner's admin key and cost nothing.
- How OpenAI names the line items of `gpt-transcribe` is checked by a live
  test that prints them; if a name holds neither `transcri` nor `whisper`,
  the reader changes.
- Another provider that reports costs only by day is added with a reader of
  its own and a `kind` in `daily_bills`.
