# speakmux Milestone 10 (Monitoring and Usage Counts) Plan

Status: accepted, 2026-12-27. Parts 1 to 5 are built; see [Outcome](#outcome).

**Goal:** two separate things, each off until someone turns it on.

1. **Monitoring** (`[metrics]`): whoever runs speakmux sees requests, errors, delays and cost in their own
   tools, such as Grafana. Nothing goes to anyone else.
2. **Usage counts** (`[telemetry]`): a gateway whose owner turned them on sends one small weekly report to
   the project. It says that a gateway is in use, on which system, and roughly how much. Nothing in it says
   who or what.

They share no setting, no code path that sends, and no page of the documentation, so that turning on one can
never be taken for turning on the other.

**Timing:** built on the release branch, moved onto main after 0.1.0 is out (planned for 29 December 2026),
and released in the version after it.

## What is there already

- The log layer (`crates/speakmux-server/src/log.rs`) builds one row for every finished speech request: side,
  route, service, model, outcome, time taken, time to the first sound, seconds or characters, estimated cost,
  and each attempt. Monitoring counts from the same row, so its numbers match **Activity** and **Usage**.
- That row already hides a model name that could be a key, and holds no text, audio, prompt, voice, key or
  header.
- There is no metrics address, no OpenTelemetry and no telemetry in the code or the design today.

## Part A: monitoring

### Two ways out, one set of numbers

| | How it works | For |
| --- | --- | --- |
| **`GET /metrics`** | Prometheus reads it every so often | Prometheus, Grafana, and the many tools that read this format |
| **OpenTelemetry push** (OTLP over HTTP) | speakmux sends the same numbers to an address you give | A gateway that nothing can reach from outside, and hosted services that take OpenTelemetry |

```toml
[metrics]
enabled = true
key = "env:SPEAKMUX_METRICS_KEY"     # needed only when another computer reads it

[metrics.otlp]                       # only if you want to push
endpoint = "http://127.0.0.1:4318"
interval_seconds = 60
temporality = "cumulative"           # Datadog needs "delta"
headers = { "api-key" = "secret:MONITORING_KEY" }
```

Turned on or off in the file, on the web page (Health check) or with `speakmux metrics on|off|status`,
without a restart.

### Who may read `/metrics`

- **Off:** the address answers 404, as any unknown address does.
- **On, without a key:** only this computer, by the rule the admin API uses.
- **On, with a key:** any computer that sends that key.
- **An app's key never opens it.** Route names, volumes and costs are the owner's business. LiteLLM, the
  closest comparison, left its metrics open at first and has asked for a key since version 1.85; Prometheus's
  own advice is to keep such an address off the open internet.

### What is counted

| Name | Kind | Labels |
| --- | --- | --- |
| `speakmux_requests_total` | count | `side`, `route`, `provider`, `model`, `outcome`, `source` |
| `speakmux_request_duration_seconds` | histogram | `side`, `route` |
| `speakmux_first_output_seconds` | histogram | `side`, `provider`, `model` |
| `speakmux_provider_attempts_total` | count | `provider`, `model`, `outcome` |
| `speakmux_provider_attempt_duration_seconds` | histogram | `provider`, `model` |
| `speakmux_audio_seconds_total` | count | `provider`, `model` |
| `speakmux_characters_total` | count | `provider`, `model` |
| `speakmux_estimated_cost_usd_total` | count | `side`, `provider`, `model` |
| `speakmux_http_responses_total` | count | `path`, `status` |
| `speakmux_live_sessions` | now | none |
| `speakmux_usage_rows_dropped_total` | count | none |
| `speakmux_build_info` | always 1 | `version` |

- `outcome` is `ok` or the error codes the log uses today, such as `provider_quota`.
- Cost is the same estimate **Usage** shows, never what a provider billed.
- A name an app made up counts as `(unknown)`. Otherwise one faulty app could make endless new series and
  fill the monitoring tool.
- No text, audio, prompt, voice, key, language, address or app name. An app's name is often a person's.

OpenTelemetry's own names for AI calls are kept out: they live in a separate, moving repository, and I found
no speech operation among what I could read. Names of our own stay stable; a later version can add theirs.

Not in this milestone: traces, and sending the log lines through OpenTelemetry.

### Ready to use

`docs/monitoring.md` with a Prometheus setup, a Grafana dashboard file to import, and four alerts: a provider
failing, a quota reached, slow answers, and spending above an amount.

### Size and speed

- **No new packages in the program.** The Prometheus format is plain text. The OpenTelemetry message is written
  by a small encoder of our own, and a test reads it back with the official OpenTelemetry package, which is
  used in tests only. The official SDK in the program was the other way: more packages, for numbers we already
  count.
- **Limits this has to meet, measured before it is offered for merging:** under 300 KB more program, under 20
  microseconds a request with metrics on, and nothing measurable with it off.
- A push that fails is dropped and logged once. It never slows or fails a request.

## Part B: usage counts

### What others learned

- **Audacity (2021)** proposed telemetry and was met with a revolt, although it became opt-in. People objected
  to data going through Google and Yandex, and to hearing of it from a code change.
- **Go (2023)** moved from on-by-default to opt-in after its users asked, and reckoned that even one install in
  a hundred gives useful numbers when there are many.
- **Syncthing** asks, shows the exact data first, and asks again when the data changes. Its report has a unique
  id, which its own users called the controversial part.
- **Navidrome** sends daily by default with a random id, and writes each report to its log.

So: ask plainly, show the exact data, no outside analytics company, no id, and the server's code in the open.

### Everything that is sent

One report a week. This is all of it:

```json
{
  "format": 1,
  "week": "2027-01-04",
  "once": "9f2c41d07be85a36",
  "version": "0.2.0",
  "system": "linux",
  "processor": "x86_64",
  "docker": true,
  "local_speech": false,
  "providers": ["deepgram", "groq"],
  "stt": "100-999",
  "tts": "10-99",
  "live": "0"
}
```

| Field | What it is | Values |
| --- | --- | --- |
| `format` | The list of fields this report follows | a number |
| `week` | The Monday of the week it is about | a date |
| `once` | A random number made for this report alone, so that a report sent twice counts once. Next week's is new, and nothing links the two | 16 characters |
| `version` | The version of speakmux | |
| `system` | The operating system | `linux`, `macos`, `windows`, `other` |
| `processor` | The kind of processor | `x86_64`, `aarch64`, `other` |
| `docker` | Whether it runs from the Docker image | yes or no |
| `local_speech` | Whether this build can run models on the computer | yes or no |
| `providers` | The kinds of provider that answered that week, from speakmux's own fixed list. Never a name you chose, nor the address of a server of yours | fixed list |
| `stt`, `tts`, `live` | How many requests, in steps | `0`, `1-9`, `10-99`, `100-999`, `1000-9999`, `10000+` |

**Never sent:** audio, text, prompts, languages, voices, keys, names of apps, routes or models, addresses,
file names, costs, error texts, the computer's name, its time zone or anything about the people who use it.

**The address you connect from** reaches the server, as with any web request. It is not in the report, and the
server neither stores nor logs it. The documentation says exactly this.

**How installs are counted without an id:** each gateway sends one report a week, so the number of reports for a
week is the number of gateways that took part. What this cannot tell: whether they are the same ones as last
week, or how many people stand behind one gateway. A dishonest sender could add false reports; the server
limits how many it takes from one place.

### Turning it on and off

| Where | What happens |
| --- | --- |
| `speakmux setup` | One question at the end, with the report shown. Pressing Enter means no, and `--yes` never says yes to this |
| Web page, Health check | A card with the exact report and a switch, off |
| `speakmux telemetry on` / `off` | Shows the report, then switches |
| `speakmux telemetry show` | Prints what would be sent now, and what was sent last, word for word |
| `config.toml` | `[telemetry] enabled = true` |
| `DO_NOT_TRACK=1` | Keeps it off, whatever the settings say |

- **Off means off:** no report is made, no number is drawn and no connection opens.
- **After turning it off** nothing more is sent. Reports already counted cannot be taken out, because nothing
  says which they were; the switch says so before you turn it on.
- **If the list of fields ever grows,** the new field is not sent until you agree again.
- **Offline:** nothing breaks and nothing is shown. It tries again later that week, then drops that week.
  Reports never pile up.
- It goes through the proxy of `[network]` when there is one.
- The first report is about the first whole week after turning it on, sent at a random time in the week after.

### Privacy rules in many countries

The strictest common rule is to ask first, say what for, and send no more than that, and this does so
everywhere rather than by country. The European Union's rules on reading data from someone's device are read
broadly by its regulators, so consent is the safe basis there. India's data protection act applies its notice
and consent rules from 13 May 2027. Because a report has no id and the server keeps only totals, little or
nothing in it should count as personal data. This is my reading, not legal advice.

### Where the counts arrive

| | Cost | Upkeep | What it keeps |
| --- | --- | --- | --- |
| **1. A small program on Cloudflare, with its database (my pick)** | $0 up to about 17,000 reporting gateways a week (my estimate, from 100,000 free row writes a day). After that, from $5 a month | None for a server. About 100 lines in the open in our repository | Weekly totals only: a report is added to the totals and thrown away |
| **2. PostHog Cloud, in Frankfurt** | $0 up to 1,000,000 reports a month | None, charts are ready made | Every report on its own, for a year, at an analytics company |
| **3. A server of your own** | The monthly price of the server | Updates, backups and outages are yours | Whatever we write |

I pick the first: the totals-only promise can be checked in the code, and no analytics company is involved,
which is what upset Audacity's users. Its request logs are on by default and can hold addresses, so the
program turns them off in its settings file.

A fourth choice costs nothing and exists already: GitHub counts downloads of each release. It shows interest,
not use.

**The address goes into every copy of speakmux**, so it should be under a domain you own. Then the counts can
move later without breaking old versions. It can share the landing page's domain.

The account, the domain and putting it online are yours; I prepare everything up to that. Totals can be shown on
a public page, as Syncthing and Go do, with small numbers left out.

## Order of work

| Part | What | Waits on |
| --- | --- | --- |
| 1 | Decision record 0018, `[metrics]`, the counting, `GET /metrics` with its key | the go-ahead |
| 2 | OpenTelemetry push | Part 1 |
| 3 | Web page card, `speakmux metrics`, `docs/monitoring.md`, dashboard and alerts | Part 1 |
| 4 | `[telemetry]`: the report, `show`, `on`, `off`, setup, the web page card, `docs/telemetry.md`, decision record 0019. Tested against a stand-in server; with no address built in, it can send nothing | the go-ahead |
| 5 | The receiving program, tested on this side only | your pick of a place |
| 6 | Put it online, build the address in, first real report from your own gateway | your account and domain |

Each part is its own pull request with its tests and documentation, after the release.

**Tests worth naming:** no key, text or address in `/metrics` or a report, with keys planted everywhere they could
leak; an app's key gets 401 on `/metrics`; a thousand made-up model names add one series; the report's fields
equal the list in the documentation, or the test fails; with the setting off, `DO_NOT_TRACK` set or no
network, a listening stand-in server receives nothing.

## Outcome

Parts 1 to 3, the monitoring:

- There are five alerts, not four: Prometheus not reaching the gateway is one of its own.
- `speakmux metrics key` makes the key that other computers need and shows it once, as an app's key is shown.
- The web page has the switch and shows how the last sending went. The key and the address to send to are
  set with the command and in the file.
- The gateway needs `reqwest` in its server crate for the sending. The program had it already.
- `check-config` did not print the fields of `[billing.openai]`. It does now.
- Measured on Linux x86-64: counting takes about 2 microseconds a request, and no difference was seen over HTTP, on
  or off. The new code of parts 1 to 4 is about 590 KB, more than the 300 KB planned for monitoring: it is spread over
  the settings, the commands and the description of the admin API, with nothing large to take out. But every
  command had a copy of the runtime of its own. They share one now, which took 710 KB off, so the program is
  about 120 KB smaller than before.
- The browser tests open Health check with both cards on, at phone and desktop size, light and dark, at 320 pixels
  and in the pseudo language. They run in CI.

Part 4, the counts in the gateway:

- The counts are read from the usage log instead of being counted a second time. A gateway without the log, or
  that keeps it for fewer than 14 days, sends no report.
- `providers` lists only entries that are still in the settings, because one that was removed has no kind.
- A no in setup is written down as `enabled = false`, so that setup does not ask again.
- While no address is built in, setup does not ask, the web page shows no card and `speakmux telemetry on` says
  that there is nothing to turn on.

Part 5, the receiver (`counts/`), for Cloudflare, as the owner chose:

- A report writes about 13 rows, measured on Cloudflare's own runtime, so the free plan has room for about 35,000
  gateways a week and not 17,000.
- It makes its database and tables itself, so putting it online is one form in the Cloudflare dashboard.
- A real gateway sent a report to it on one computer. It is not online yet.

## Sources

Read on 27 December 2026.

- Go: https://research.swtch.com/telemetry-opt-in
- Audacity: https://hackaday.com/2021/05/17/telemetry-debate-rocks-audacity-community-in-open-source-dustup
- Syncthing: https://forum.syncthing.net/t/ok-to-collect-anonymous-usage-data/123
- Navidrome: https://www.navidrome.org/docs/usage/admin/insights
- LiteLLM metrics: https://docs.litellm.ai/docs/proxy/prometheus.md
- Prometheus security: https://prometheus.io/docs/operating/security
- Datadog and OpenTelemetry metrics: https://docs.datadoghq.com/fr/opentelemetry/setup/otlp_ingest/metrics/
- Cloudflare prices and logs: https://developers.cloudflare.com/workers/platform/pricing/index.md and
  https://developers.cloudflare.com/workers/observability/logs/workers-logs/index.md
- PostHog prices and storage: https://posthog.com/pricing.md and https://posthog.com/eu
- India's dates: https://www.azbpartners.com/bank/update-indias-digital-personal-data-protection-framework-comes-into-effect/
- The European guidelines on reading data from a device (found by search, not read in full):
  https://edpb.europa.eu/system/files/2024-10/edpb_guidelines_202302_technical_scope_art_53_eprivacydirective_v2_en_0.pdf
