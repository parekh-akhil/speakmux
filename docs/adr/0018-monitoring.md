# 0018. Numbers for the owner's own monitoring

## Status

Accepted, 2026-12-27. Built.

The plan that builds this record is [stage 10](../plans/2026-12-27-m10-monitoring-and-usage-counts.md). Usage
counts that go to the project are another thing, in [0019](0019-usage-counts.md).

## Context

Whoever runs a gateway for others wants to be told when a provider fails or a day costs too much, in the tool
they already look at. Activity and Usage show the same numbers, but only to who opens the page.

Two forms cover most tools: the text that Prometheus reads, and OpenTelemetry's metrics over HTTP. The first is
fetched, the second is sent, which a gateway behind a firewall needs.

## Decision

### 1. Off, and turned on by the owner

`[metrics]` is off. While it is, nothing is counted and `/metrics` is 404 as any unknown path. It is turned on
in the file, on Health check or with `speakmux metrics on`, without a restart.

### 2. The numbers come from the row of the usage log

The log layer already makes one row for every speech request, with the names that could be a key taken out. The
metrics count from the same row, so they cannot disagree with Activity and Usage, and what is kept out of the
one is kept out of the other. They count with the usage log off too.

A model that the gateway passes over because it cannot take the request was not called. It is counted apart, in
`speakmux_provider_refusals_total`, so that an alert about a failing provider is about the provider.

### 3. Only names of the owner's, and fixed words

A label holds a route, a provider entry or a model of the configuration, or a word from a fixed list. A name
that an app made up counts as `(unknown)`: one faulty app could otherwise make series without end and fill the
memory of the gateway and of the tool. The name of an app is left out because it is often a person's.

### 4. An app's key does not open them

The numbers say what the owner's routes are called and what they cost. Without a key of their own they are
answered only on this computer, by the rule of the admin API. `key` in `[metrics]` opens them to who sends it,
and it opens nothing else.

A proxy on the same computer can hide that a request came from elsewhere. The admin API has a password behind this
rule and the numbers have nothing, so the command that turns them on and the guides say to make a key then.

### 5. No package of OpenTelemetry's in the program

The text of Prometheus is lines. The message of OpenTelemetry is a few nested fields in protobuf, and a small
encoder of ours writes it. The SDK was the other way: many packages and a second count of what is counted
already. The danger of writing it ourselves is to write it wrongly, so a test reads the message back with
OpenTelemetry's own package, which only the tests use.

### 6. The same names both ways

Prometheus turns OpenTelemetry's `speakmux.request.duration` with the unit `s` into
`speakmux_request_duration_seconds`. The names were chosen so that both ways arrive at one name, and a dashboard
made for one works for the other.

OpenTelemetry has names of its own for calls to AI models. They still change, and we found none for speech, so
ours are our own. Theirs can be added beside them later.

### 7. A sending that fails is not kept

The next one holds its numbers too: totals since the start by nature, and `delta` because it counts from the last
one that arrived. Nothing piles up. The log says once that sendings fail and once that they arrive again. The
last numbers are sent when the gateway stops.

## Consequences

- Reading `/metrics` is not logged and not counted, because tools do it every few seconds. A refused read is.
- The numbers start at zero with each start. Prometheus expects that. Totals over months are in Usage.
- Each run has a random `service.instance.id`, so a tool that keeps a series for each sees a new one after a
  restart.
- The bounds of the histograms are fixed. To change them later breaks the comparison with older numbers.
- The names and labels are part of what a new version may not change without saying so in the changelog.
- Traces, and logs over OpenTelemetry, are not built.
