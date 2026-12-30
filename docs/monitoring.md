# Monitoring

speakmux can give your own monitoring tool numbers about its requests: how many there were, how they
ended, how long they took and what they are estimated to cost. Prometheus and the tools that read its
format can fetch them, and speakmux can send them to an OpenTelemetry collector.

It is off until you turn it on. Nothing goes to anyone but the tool you choose. The
[usage counts](telemetry.md) for the project are something else, with a switch of their own. The reasons for the
rules here are in [decision record 0018](adr/0018-monitoring.md).

> Version 0.1.0 does not have it yet. It comes with the next one.

## Turn it on

```sh
speakmux metrics on
```

`speakmux metrics off` turns it off, and **Health check** on the web page has the same switch. In
`config.toml` it is:

```toml
[metrics]
enabled = true
```

Now `http://127.0.0.1:8080/metrics` answers programs on the same computer. An app's key does not open it,
because the numbers name your routes and say what they cost.

## Prometheus

On the same computer, add this to `prometheus.yml`:

```yaml
scrape_configs:
  - job_name: speakmux
    static_configs:
      - targets: ["127.0.0.1:8080"]
```

From another computer or another container, Prometheus needs a key of its own:

```sh
speakmux metrics key
```

It shows the key once and keeps it in `secrets.toml`. From then on every reader needs it, on the same
computer too. Put it in a file that only Prometheus can read:

```yaml
scrape_configs:
  - job_name: speakmux
    authorization:
      credentials_file: /etc/prometheus/speakmux-key
    static_configs:
      - targets: ["speakmux.example:8080"]
```

speakmux speaks HTTP without TLS, so between computers let a proxy with HTTPS stand in front of it, and add
`scheme: https`. Do not open `/metrics` to the internet; see
[Before you expose the gateway to a network](configuration.md#before-you-expose-the-gateway-to-a-network).

## Grafana

[monitoring/grafana-dashboard.json](monitoring/grafana-dashboard.json) is a dashboard with requests, errors,
delays, providers and cost. In Grafana choose **Dashboards**, **New**, **Import**, upload the file and choose
your Prometheus.

## Alerts

[monitoring/prometheus-alerts.yml](monitoring/prometheus-alerts.yml) has five rules for Prometheus: speakmux
cannot be reached, a provider keeps failing, a quota is used up, speech takes long to begin, and the
estimated cost of a day is over an amount. Set the amounts to yours, then name the file under `rule_files`.

## OpenTelemetry

When nothing can reach the gateway from outside, or your tool takes OpenTelemetry, speakmux sends the same
numbers itself:

```toml
[metrics]
enabled = true

[metrics.otlp]
endpoint = "http://127.0.0.1:4318"
```

It sends them every 60 seconds and once more when it stops, over HTTP in OTLP's binary form, to `/v1/metrics`
below the address. A hosted service also wants a key in a header, kept outside the file:

```toml
[metrics.otlp]
endpoint = "https://otlp.example.com"
headers = { "api-key" = "env:MONITORING_KEY" }
temporality = "delta"
```

Most tools take the default, `cumulative`. Some, such as Datadog, need `delta` and drop the other without an
error. [`[metrics.otlp]`](configuration.md#metricsotlp) lists every setting. Each run of the gateway has a random
`service.instance.id`, so that two gateways do not write over each other's numbers.

A sending that fails is not tried again before its next turn, and nothing is lost by it: the next one holds
its numbers too. The log says when sendings begin to fail and when they arrive again, and
`speakmux metrics status` says how the last one went.

## The numbers

| Name | Labels | What it is |
| --- | --- | --- |
| `speakmux_requests_total` | `side`, `route`, `provider`, `model`, `outcome`, `source` | Speech requests that ended |
| `speakmux_request_duration_seconds` | `side`, `route` | Time from a request to the end of its answer, without live transcriptions |
| `speakmux_first_output_seconds` | `side`, `provider`, `model` | Time to the first sound of streamed speech, or to the first words of streamed text |
| `speakmux_provider_attempts_total` | `provider`, `model`, `outcome` | Tries of one model of a provider. One request can have several |
| `speakmux_provider_attempt_duration_seconds` | `provider`, `model` | Time a try took. One that the gateway refused itself, such as a text over a model's limit, is not in it |
| `speakmux_audio_seconds_total` | `provider`, `model` | Seconds of audio that were transcribed |
| `speakmux_characters_total` | `provider`, `model` | Characters of text that were spoken |
| `speakmux_estimated_cost_usd_total` | `side`, `provider`, `model` | Estimated cost in US dollars, as **Usage** shows it. It is not what a provider billed, and a model without a price has none |
| `speakmux_http_responses_total` | `path`, `status` | Answers to every HTTP request, those that were refused without a key too |
| `speakmux_live_sessions` | none | Live transcriptions that are open now |
| `speakmux_usage_rows_dropped_total` | none | Requests the usage log could not keep because it was too busy |
| `speakmux_build_info` | `version` | Always 1 |

Times are histograms: each has `_bucket`, `_sum` and `_count`.

| Label | Values |
| --- | --- |
| `side` | `stt` for speech to text, `tts` for text to speech |
| `route` | The route or `provider/model` the request named, or `(unknown)` for a name your settings do not have |
| `provider`, `model` | Those that answered, by the name in your settings. Not there when none did |
| `outcome` | `ok`, or the [error code](api.md#errors) |
| `source` | `app`, or `playground` for **Speak** and **Listen** on the web page |
| `path` | The path of the route, or `(other)` |

The numbers start at zero each time speakmux starts and when you turn them on, which Prometheus expects.
Changing other settings keeps them. They count with the usage log off, too.

They hold no text, audio, prompt, voice, key, language or address, and not the name of the app that asked.
**Usage** on the web page shows requests and cost by app.

Reading `/metrics` is not written to the log and not counted, because tools read it every few seconds. A
read that was refused is.
