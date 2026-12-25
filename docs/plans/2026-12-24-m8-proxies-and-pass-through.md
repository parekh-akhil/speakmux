# speakmux Milestone 8 (Outbound Proxies and Pass-Through) Implementation Plan

Status: accepted, 2026-12-25. The owner took every suggested answer. Parts 1 and 2 are built; see [Outcome](#outcome).

**Goal:** two things that a gateway between apps and speech providers still lacks:

- **Outbound proxies.** A gateway on a network that lets nothing out directly, or that wants one
  provider reached from another address, sends its calls through a proxy named in the settings.
- **Pass-through.** An app that needs something speakmux has no field for calls the provider's own API
  through the gateway, with its gateway key. The provider's key stays in the gateway.

```toml
[proxies.office]
url = "http://proxy.example:3128"
username = "speakmux"
password = "secret:OFFICE_PROXY_PASSWORD"

[providers.deepgram]
credentials = ["secret:DEEPGRAM_KEY"]
proxy = "office"
passthrough = "speech"
```

```python
# Deepgram's own SDK. Only the address and the key change.
address = "http://127.0.0.1:8080/passthrough/deepgram"
client = DeepgramClient(api_key="smx_...", environment=DeepgramClientEnvironment(base=address, ...))
```

**Architecture:** every call to a provider already goes out on an HTTP client that the registry hands
to the adapter (`ProviderContext`). A proxy is a property of that client, so no adapter changes: the
registry builds one client per proxy in use and gives each key the right one. Pass-through is one new
route of the server that uses the same clients and keys, and shares nothing with chains.

**Tech stack:** what is there. `reqwest` 0.13.5 has HTTP and HTTPS proxies built in, and SOCKS behind its
`socks` feature, which by its feature list adds no other package. No new package is planned.

**Spec:** `docs/design.md` sections 5.4, 5.5, 5.8, 7 and 9, and a new decision record, 0017 (0014 is kept
for live transcription and 0016 for local engines).

**Depends on:** main at `a66e1c3`.

## What there is today

Read on main at `a66e1c3`, 2026-12-24.

- **One client for all.** `registry::targets` builds one `reqwest::Client` and shares it among all keys.
  Three other places build their own: the key test (`registry::test_key`), the reading of OpenAI's daily
  costs (`daily_bills.rs`), and the commands' calls to the gateway, which rightly use no proxy.
- **A proxy of the environment is used already, and nothing says so.** By reqwest's documentation a client
  takes `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` and `NO_PROXY` from the environment, and speakmux does not
  turn that off. A gateway started in the background does not see the variables of a terminal.
- **Live transcription will follow by itself.** The branches `live-transcription`,
  `live-gemini-and-gnani` and `live-listen-page` open their WebSocket with the adapter's own client and
  upgrade it, so they go through its proxy with no change there.
- **App keys have no limits.** Every gateway key may use every model. The model lists of stage 4h say
  what a *provider's* key can use, not what an app may use.
- **The usage log holds speech requests only.** Each row must be `stt` or `tts`.
- **Each provider sends its key as one fixed header:** `Authorization: Bearer` (Groq, OpenAI, compatible
  servers), `Authorization: Token` (Deepgram), `x-goog-api-key` (Gemini), `X-API-Key-ID` (Gnani). So all
  of today's kinds can have pass-through.

## Decisions

### 1. What uses a proxy when a provider names none **(owner)**

- **Suggested: one proxy for the whole gateway, if you set one.** `[network] proxy = "office"` covers every
  provider, and later the downloads of local models. A provider or a single key can name another, or
  `"direct"` for none. With no `[network] proxy`, the environment's variables count, as they do today, and
  `check-config` says when they do.
- Or: only what a provider or key names. The environment is ignored, so a gateway that works through
  `HTTPS_PROXY` today would stop working until it is named.

### 2. Whether pass-through is on **(owner)**

- **Suggested: off, and turned on for each provider,** with `passthrough` in its entry or a switch on the
  page.
- Or: on for every provider. Nothing to set up, but each app key could then do more with your provider
  keys than it can today, without you having chosen it.

### 3. Which of a provider's endpoints it reaches **(owner)**

A provider's key often opens more than speech. Deepgram's API makes new API keys at
`POST /v1/projects/{id}/keys`; OpenAI's can delete a model of the account.

- **Suggested: `"speech"`, only the speech endpoints and the list of models,** from a short list of methods
  and paths per kind (see "The speech endpoints"). `passthrough = "all"` opens the whole API for someone who
  wants it, with a warning in `check-config` and on the page.
- Or: always the whole API, as the design says it ("unchanged"). It is simpler, and an app with a gateway
  key can then manage your account at the provider, as far as the provider's key may.

One thing the list cannot do: Gemini's speech and chat models share one endpoint, so an app that may use
pass-through for Gemini can also use its chat models on your key.

### 4. Which apps may use it **(owner)**

- **Suggested: a switch on each app key, off at first.** Keys written in the settings file under
  `[server.auth]` may use it wherever it is on, because they have no switch and only you can write them.
- Or: every app key, once a provider has it on.

### 5. What the usage log says of it **(owner)**

- **Suggested: count it, and give no cost.** Each call is logged with its app, provider, endpoint, status,
  time and size, and Usage shows a line of its own: "42 pass-through calls, cost not known". What OpenAI
  billed by day already includes them, because OpenAI reports the whole account.
- Or: estimate where possible. It means reading each provider's answers for seconds, characters and tokens,
  so each kind needs code and tests of its own, and it would still be wrong for what speakmux has no price
  for. It can be added per provider later.

### 6. Where it can be set **(owner)**

- **Suggested: file, page and commands, all in this milestone,** as for providers and app keys.
- Or: the settings file only at first. About half the work; the page and the commands follow after the
  release.

### 7. Smaller choices, decided here

Proxies:

- **Kinds:** `http://`, `https://` and `socks5://`. With SOCKS the proxy looks up names, so nothing is asked
  of the local network's name server. SOCKS4 is refused.
- **The password** is `env:NAME` or `secret:NAME`, never text. An address with a user name or password in it
  is refused without repeating it. The user name is plain text, or a reference where it is private too, as
  with proxy services that put a customer number in it.
- **One key of several** gets a proxy in a table beside `credentials`:
  `key_proxies = { "secret:DEEPGRAM_KEY_2" = "paris" }`. The list of keys keeps its form, and removing or
  importing a key on the page keeps the table right.
- **Everything for a provider uses its proxy:** speech, live sessions, voice and model lists, key tests, the
  reading of bills, and pass-through. `[billing.openai]` gets a `proxy` of its own, since it belongs to no
  entry.
- **A server on this computer** (`base_url` on `127.0.0.1`, `::1` or `localhost`) never uses the
  whole gateway's proxy, only one its entry names.
- **There is no way around a proxy that fails.** The call fails as a provider that cannot be reached does,
  the chain moves on, and the message says that the proxy was the problem.
- **A name that no `[proxies.NAME]` has** is an error with its line, as any unknown name is. `direct` cannot
  be the name of a proxy.

Pass-through:

- **The path is the provider's own.** Replace `https://api.deepgram.com` with
  `<gateway>/passthrough/deepgram` and the rest stays. For `openai_compatible` it replaces the `base_url`,
  so an app cannot reach what else runs on that server.
- **The gateway key goes where the provider's key would:** vendor SDKs send it in the provider's own header,
  so that header is accepted beside `Authorization: Bearer`, on these paths only.
- **Which provider key:** the first of the entry, or the next in turn with `round_robin`. No retry and no
  fallback: the app gets the provider's answer, errors included.
- **WebSocket is refused** with `unsupported_capability`, and the message names `/v1/realtime` once that is
  on main.

### Not in this plan

- WebSocket pass-through, and a retry or fallback for pass-through.
- Limits on what an app may spend or how often it may call. App keys have none anywhere yet.
- Proxy lists that rotate, and automatic configuration files (PAC).
- What a reverse proxy in front of the gateway may say of a client. That is the separate security fix.

## The speech endpoints

What `passthrough = "speech"` lets through. Any other method or path gets 404 and never reaches the
provider. The exact paths are checked against each provider's documentation when Part 3 is built.

| Kind | `GET` | `POST` |
| --- | --- | --- |
| `deepgram` | `/v1/models`, `/v1/models/{id}` | `/v1/listen`, `/v1/speak` |
| `gemini` | `/v1beta/models`, `/v1beta/models/{id}` | `/v1beta/interactions`, `/v1beta/models/{id}:generateContent`, `...:streamGenerateContent` |
| `gnani` | none | `/stt/v3`, `/api/v1/tts/inference`, `/api/v1/tts/sse` |
| `groq` | `/openai/v1/models`, `/openai/v1/models/{id}` | `/openai/v1/audio/transcriptions`, `.../translations`, `.../speech` |
| `openai` | `/v1/models`, `/v1/models/{id}` | `/v1/audio/transcriptions`, `.../translations`, `.../speech` |
| `openai_compatible` | `/models`, `/models/{id}` | `/audio/transcriptions`, `/audio/translations`, `/audio/speech` |

## What keeps the provider's key safe

An app must not be able to read the key, or send it anywhere but to the provider.

1. **Only the host of the kind.** The address is built from the fixed root and the path, never from anything
   that names a host. Afterwards the scheme, host and port are compared with the root, and a difference is
   refused.
2. **No path that climbs.** `..` and `.`, plain or encoded, an encoded `/` or `\`, a `\` and an empty first
   part are refused before the address is built. The list of endpoints is matched on what is left, so
   `/v1/speak/../projects` is refused and not tidied up.
3. **Redirects are not followed.** A redirect of the provider becomes a 502 `provider_error` with no
   `Location`, so neither the provider's key nor the app's own goes to another host.
4. **The app's key never leaves.** `Authorization` and every header a kind uses for a key are removed, then
   the provider's one is set. A query that carries a key (`key`, `api_key`, `access_token`, `token`) is
   refused with 400, because it would be sent on.
5. **Also removed on the way out:** `Cookie`, `Origin`, `Referer`, `Host`, `Forwarded`, `X-Forwarded-*`,
   `X-Real-IP`, `Proxy-*`, `X-Speakmux-*` and the headers that belong to one connection.
6. **Also removed on the way back:** `Set-Cookie` and connection headers. A key that the provider repeats in
   a header is redacted. A body is passed on as it is: today's providers do not repeat a whole key in one, and
   the tests of each kind look for it.
7. **An answer cannot act as the gateway's page.** It comes from the address of the admin page, so it always
   carries `X-Content-Type-Options: nosniff` and a policy that runs no script. A browser that opens a
   pass-through address gets the answer or an error, never the page.
8. **Logs** hold the entry, the method, the matched endpoint with its `{id}` unfilled, status, time and
   sizes. Under `"all"`, an endpoint not in the list above is written `(other)`. No query, header or body is
   ever logged.

The body is held to `max_request_bytes`. The provider has `direct_deadline_ms` to begin its answer, which is
then sent on as it arrives and ends if it is silent for `[streaming] idle_timeout_ms`.

## What keeps a proxy's password safe

- It is resolved once, where provider keys are, and goes only into the client. It never enters an address,
  so no message about an address can hold it. `Debug` of a proxy shows its name.
- The admin API and the page show a proxy's name, kind, host and port, and whether a password is set.
- reqwest's own error text is never shown, as today.
- `check-config` warns when a password goes to an `http://` or `socks5://` proxy that is not on this
  computer, because it crosses the network unencrypted, and when an `http://` provider address is reached
  through a proxy, because the proxy can then read the provider's key. With `https://` providers it sees
  only the host's name.

## Usage

Pass-through calls get a table of their own, because a row of the present one must be speech to text or text
to speech, and every sum there means that. A row has the time, entry, method, endpoint, status, outcome,
latency, bytes both ways and the app. It keeps to the same retention. The migration takes the next free
number: `live-transcription` has 10.

## Hard cases

1. The proxy refuses the password (407): the message names the proxy and says so. With an `http://`
   provider address the proxy's 407 looks like the provider's answer; it must not be read as a wrong
   provider key.
2. The proxy is down and every provider of a chain uses it: each fails once, quickly, and the answer says
   `chain_exhausted`. After the proxy is corrected in the settings, the targets are tried again at once: health
   is not carried over for a key whose proxy changed.
3. A proxy is renamed or removed while an entry names it: the page refuses and names the entries.
4. A company proxy that opens TLS with its own certificate: it works when that certificate is in the
   system's store, which the gateway already uses (verify).
5. `NO_PROXY` in the environment while a proxy is named in the settings: the settings win.
6. A long streamed answer or a live session through a proxy that cuts idle connections: a break, handled as
   any break.
7. The app leaves in the middle of a pass-through answer: the call to the provider is dropped too.
8. A provider entry named `v1` or `admin`: no clash, since the entry comes after `/passthrough/`.
9. Authentication is off (allowed on a loopback address only): pass-through works for programs on this
   computer wherever it is on, and requests from other sites' pages are refused, as for `/v1`.
10. An entry of several keys, one through a proxy and one direct: each key keeps its own client, in chains
    and in pass-through.

## Parts

Each part is one pull request that leaves main working, with its docs, changelog and tests. Pushing, opening
and merging wait for the owner, as in the other stages.

| Part | Branch | What it adds |
| --- | --- | --- |
| 1 | `outbound-proxies-ycef2r` | `[proxies]`, `[network]`, `proxy` and `key_proxies`, one client per proxy, key tests and bills through it, `check-config`, `docs/proxies.md`, decision record 0017 |
| 2 | `proxy-settings` | Outbound proxies on Settings, a proxy per service and key on Services, `speakmux proxy add`, `list`, `remove`, and `--proxy` on `provider add` |
| 3 | `pass-through` | The `/passthrough/` route, its endpoints, the log table and the migration |
| 4 | `pass-through-settings` | The switch per service and per app key, the line on Usage, the commands, `docs/pass-through.md` |

If decision 6 is "file only", Parts 2 and 4 wait, and the switch per app key moves into Part 3.

**Order with other work:** Part 1 changes `registry_targets.rs`, `registry.rs` and the config loader. The
streaming branches hardly touch those. Part 3 changes `app.rs`, `auth.rs` and the migrations, which they and
the security fix also change, so it is best started after streaming Part 4 is on main. The local engines
take their download client from the function Part 1 adds for `[network] proxy`.

## Tests

- **A small proxy in the test kit,** for HTTP (`CONNECT` and plain) and SOCKS5, with and without a password,
  that counts what went through it. For each provider kind: speech both ways, voices, key test and bill go
  through it, and nothing goes around it. This is the test the manifest's `outbound_proxy` asks for.
- **Pass-through, for each kind,** against a local server: the provider sees its own key once and no part of
  the gateway's; body, status and answer arrive byte for byte, streamed ones as they come.
- **Attacks:** a table of paths (climbing, encoded, doubled, another host, `@`, backslash), redirects to
  another host, keys in queries, two keys in two headers. The local server counts calls: none may arrive.
- **No secret in any output:** proxy passwords, provider keys and gateway keys are searched for in every
  answer, log line, error and report.
- **The environment:** a proxy variable counts when nothing is named, and does not when something is.
- **On the owner's PC, for `done`:** one short run through a real proxy, and one pass-through call per provider
  with its own SDK or `curl`. A few clips, under 5 cents in all.

## To verify while building

- That reqwest without its `system-proxy` feature still reads the environment's variables, as its
  documentation and speakmux's own tests imply.
- Which name lookup reqwest does for `socks5://` and `socks5h://`.
- How reqwest reports a refused `CONNECT` and a 407, so that the message can name the proxy.
- Whether reqwest sends `x-goog-api-key` and `X-API-Key-ID` on after a redirect to another host. It drops
  `Authorization` there. If it does send them, the adapters' clients get the same rule as pass-through, in
  Part 1.
- That a live session's upgrade works through each kind of proxy.

## Outcome

### Part 1, outbound proxies

Built as planned. What differs, and what the open questions came to:

- A failure says that the proxy was the cause, and does not name the proxy: the message is made where the
  adapter reads the HTTP library's error, which knows no names. `could not connect to the provider through
  the proxy` is all that a SOCKS5 proxy gives, whatever went wrong.
- The clients live in `speakmux-core` (`outbound::Clients`), not in the registry, so that the local engines'
  downloads can use them without the provider crate.
- reqwest does read the environment's variables without its `system-proxy` feature. A test starts the gateway
  with `HTTP_PROXY` set and shows that it counts when nothing is named and does not when something is.
- reqwest looks names up itself for `socks5://` and leaves them to the proxy for `socks5h://`. The gateway
  dials `socks5h://` for the `socks5://` of the file.
- reqwest does send `x-goog-api-key` and `X-API-Key-ID` on after a redirect to another host. The clients of
  the adapters now follow a redirect only within one origin.
- A user name may have 255 bytes, the most SOCKS5 has room for.
- A live session goes through both kinds of proxy. The kit replays one through each for Deepgram, Gemini and
  Gnani.
- Still open: one short run through a real proxy on the owner's PC, for `done` in the manifests.

### Part 2, proxies on the page and in the commands

Built as planned. What differs:

- The page has no Settings page, so the proxies are a panel on Services, next to what they are for.
- The commands also have `speakmux proxy use`, which chooses what goes through a proxy. Without it, a
  proxy added from a terminal could only be used by editing the file.
- `--proxy` of `provider add` tests the key through the proxy before anything is saved. For another key of a
  provider that is there, it sets the way of that key only.
- The page and the commands never show a proxy's user name, only that there is one.

### Part 3, pass-through

Built as planned. What differs, and what came up:

- The app keys that were made on the page cannot use it until Part 4, which has their switch. The column for
  it is there and off, and the gateway holds to it.
- Calls have a table of their own, `passed_calls`, not rows among the speech requests: every sum of Usage
  counts on a request being speech.
- Only a call that was sent has a row. One that is refused before that has its line in the log.
- An answer carries a policy that runs no script. It comes from the address of the web page, and with `"all"`
  it can be any file of the account.
- While authentication is off, a request with the `Origin` of another site is refused too. Browsers that send no
  `Sec-Fetch-Site` say only there where a page is from.
- A redirect is an error, not an answer: an app's library would follow it with the gateway key.
- Gemini has one address for speech and text, so `"speech"` cannot keep an app from chatting with its models.
  `check-config` says so.
- Still open: one call per provider with its own SDK or `curl` on the owner's PC, for `done` in the manifests.

### Part 4, pass-through on the page and in the commands

Built as planned. What differs:

- The switch of an app's key shows once a service has pass-through on, so that the page of someone who does not
  use it stays as it was.
- Usage has a table of its own for these calls, by service and app, and not one line: who made them is what an
  owner wants to know when the provider's bill is higher than the sums.
- The commands are `provider passthrough` and `key passthrough`.
