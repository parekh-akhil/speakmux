# 0019. Usage counts for the project, for those who want to send them

## Status

Accepted, 2026-12-27. The gateway's side is built. No address is built in, so no version sends anything yet.

The plan is [stage 10](../plans/2026-12-27-m10-monitoring-and-usage-counts.md), part 4.

## Context

Nobody can tell from the outside whether a self-hosted program is used, on which systems and for what. Downloads
say something about interest and nothing about use. Other projects learned what people object to: data that is
sent before they are asked, a company in the middle, and a number that follows one installation for ever.

speakmux carries what people say. It has more reason than most programs to be careful, in every country, and
not only where a law asks for it.

## Decision

### 1. Off, and turned on by an answer that is a yes

`[telemetry]` is off. `speakmux setup` asks once, with the whole report on the screen, and Enter means no.
`--yes`, which takes the suggested answers, does not say yes to this. A no is written down, so nobody is asked
twice. `DO_NOT_TRACK` keeps it off whatever the settings say.

### 2. One report a week, with steps in place of numbers

The list of fields is in [telemetry.md](../telemetry.md), and a test holds the page and the report together.
Requests are counted in six steps. The kinds of provider come from a fixed list. What the owner named is never
in it.

### 3. No number that stays

A number for each installation would count gateways better and could show whether they stay. It would also make a
history of each. A gateway sends one report for a week, so the reports of a week are the gateways of that week,
and that is enough. The random number in a report is only for one that arrives twice, and is new each time.

### 4. The counts are those of the usage log

The report is made from the rows that the gateway keeps for its owner. Nothing more is counted for it, so with
the counts off there is nothing anywhere that was made for them, and what a report would say can be shown
before anybody agrees. Who turned the usage log off sends no report: a count of zero would be untrue.

### 5. At a random time, and not for long

A report goes in the first five days of the week after, at a random time. One that does not arrive is tried every six
hours until the week ends, and then dropped. It never holds up a request, and a failure is not shown to an
owner who cannot do anything about it.

### 6. A longer list needs a new yes

A field more is a new `format`. Who agreed to this list goes on sending this list. The version that adds one has
to bring a setting that says which list was agreed to; it is not here yet because there is one list.

### 7. The address is built in, in one place

It will be under a domain of the project, so that what stands behind it can move without a new version. Until
there is one, the program sends nothing, does not ask in setup and does not show the switch.

## Consequences

- The project cannot tell whether a gateway stays, how many people use one, or whether a report is honest.
- Reports that were counted cannot be taken out again, because nothing says whose they were. The page says so.
- An address on the internet reaches the server with each report, as with any request. The server has to be
  set up so that it keeps none, and its code has to be open for that to be believed. Cloudflare still sees it, as any
  host would.
- The report and the server have to agree on the fields. The server's code is in `counts/`, and a test compares them.

## Where they arrive

A Worker at Cloudflare with a small database, at an address under speakmux.com (the owner's choice, 2026-12-27). It
keeps only how many reports of a week had each value of each field, so the numbers of one gateway cannot be put
together again. An analytics service would have kept every report, at a company whose business is to know such things.
A server of our own would have needed updates and someone awake. The logs of requests are off in its settings
file, where everyone can see it.
