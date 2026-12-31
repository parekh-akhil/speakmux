# Usage counts for the project

speakmux can tell its developers, once a week, that a gateway is in use, on which kind of system and about how
much. It helps them decide what to work on. **It is off unless you turn it on.** While it is off nothing is
made or sent, and the last report that was sent is all that is kept, to show it to you.

This is not [monitoring](monitoring.md), which gives numbers about your gateway to a tool of your own.

> Version 0.1.0 does not have this. The next one does, but it has no address to send to, so it sends nothing
> and does not ask you. The page describes what a version with an address does.

## Everything that is sent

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
| `format` | The list of fields the report follows: this one | `1` |
| `week` | The Monday of the week it is about, in UTC | A date |
| `once` | A random number made for this report alone, so that a report that comes twice counts once. The next report has a new one, and nothing links the two | 16 characters |
| `version` | The version of speakmux | |
| `system` | The operating system | `linux`, `macos`, `windows`, `other` |
| `processor` | The kind of processor | `x86_64`, `aarch64`, `other` |
| `docker` | Whether it runs from the Docker image of speakmux | `true`, `false` |
| `local_speech` | Whether this build can run speech models on the computer | `true`, `false` |
| `providers` | The kinds of provider that answered in that week, never the name you gave one or its address | The [kinds](configuration.md#provider-entries-providersname) speakmux has |
| `stt`, `tts`, `live` | How many requests there were for speech to text, for text to speech and for live transcription, those that failed too, as a step. A live transcription that went on with another provider counts once for each | `0`, `1-9`, `10-99`, `100-999`, `1000-9999`, `10000+` |

**Never sent:** audio, text, prompts, languages, voices, keys, the names of apps, routes and models, addresses,
file names, costs, error messages, the name of the computer, its time zone, or anything about the people who
use it.

**What happens to it:** the server adds one to the totals of the week for each value in the report, each field on
its own, and throws the report away. It keeps the random number until reports of that week are no longer taken,
about two weeks. [Its code](../counts/) is in this repository.

**The address you connect from** reaches the server, as with anything sent over the internet. It is not in the
report. The server uses it for a minute, to refuse whoever sends many reports at once, and neither keeps it nor writes
it to a log. The server runs at Cloudflare, which carries the connection and so sees the address, as any host does.

There is no number that stays with your gateway. The project can count the reports of a week, but cannot tell
whether they come from the same gateways as last week's.

## See it, turn it on, turn it off

```sh
speakmux telemetry show    # what a report would say now, and the last one that was sent
speakmux telemetry on
speakmux telemetry off
```

**Health check** on the web page shows the same report beside a switch, and `speakmux setup` asks once, where
pressing Enter means no. A setup with `--yes` never turns it on. In `config.toml` it is:

```toml
[telemetry]
enabled = true
```

`DO_NOT_TRACK=1` in the environment of the gateway keeps it off whatever the settings say.

**Undo** on the web page never turns it on: a no stays when you go back to earlier settings.

After you turn it off nothing more is sent. Reports that were counted before cannot be taken out, because
nothing says which they were.

## When a report goes

- The first one is about the first whole week after you turned it on, from Monday to Monday in UTC. It goes at a
  random time in the week after.
- A report that does not arrive is tried again every six hours until that week has ended, and then dropped. A
  gateway without a way out works as before and shows no error.
- It goes the way of your calls to providers: through the proxy of [`[network]`](configuration.md#network) when
  there is one.
- The counts come from the [usage log](configuration.md#usage), which speakmux keeps for you anyway. With the
  log off, or with `retention_days` below 14, no report can be made, so none is sent.
- If a later version wants to send one field more, it goes on sending these until you agree to the new list.

The rules behind this are in [decision record 0019](adr/0019-usage-counts.md), and the code is
[in one folder](../crates/speakmux-server/src/telemetry/).
