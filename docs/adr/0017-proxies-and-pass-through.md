# 0017. Outbound proxies, and pass-through of a provider's own API

## Status

Accepted, 2026-12-25. The outbound proxies (points 1 to 4) are built, and so is
pass-through (points 5 to 9) for keys of `[server.auth]`. The switch for an app's key, on
the web page and in the commands, is still to come.

The plan that builds this record is [stage 8](../plans/2026-12-24-m8-proxies-and-pass-through.md).

## Context

Some networks let nothing out except through a proxy, and an owner may want one
provider reached from another address. The gateway used one HTTP client for every
call. That client already took a proxy from the environment, and nothing said so.

An app may also need something of a provider that speakmux has no field for. It
could only get it with the provider's key in its own hands.

## Decision

### 1. One proxy for the gateway, and exceptions by name

`[proxies.<name>]` describes a proxy and `[network] proxy` names the one that
everything uses. A provider entry can name another with `proxy`, and a single key
with `key_proxies`. `"direct"` means none. With nothing named, the environment's
variables count as before, because a gateway that works through `HTTPS_PROXY` today
must not stop working; `check-config` now says when they do.

The proxies of keys are a table beside `credentials`, not a new form of its
entries, so files, the page and the commands that read that list stay as they are.

A server on this computer is not reached through the gateway's own proxy, which
could not find it.

### 2. A proxy is a property of the HTTP client

There is one client for each proxy, one for the environment and one for no proxy.
The registry gives each key the client of its way out, so no adapter knows of
proxies and none can forget one. The conformance kit has a proxy of its own, HTTP
and SOCKS5, in front of a host that no name server knows: a call that goes around it
cannot arrive. Every adapter has to pass that check, `common.outbound_proxy`.

### 3. A proxy that fails is not gone around

A call that went out directly in its place could reveal what the proxy was there to
hide. The failure is a transport failure, so the chain moves on. A 407 is the proxy's
and is never counted against the provider's key.

The HTTP library has no type for a proxy's failure, so it is recognised by the
library's words. A test holds us to them.

### 4. Names, passwords and redirects

The proxy looks up host names, also with `socks5://`, which other programs often take
to mean the opposite: a network that needs a proxy often cannot look the names up,
and a name server should not learn what the proxy hides. SOCKS4 is refused.

A password is `env:NAME` or `secret:NAME`, never text and never part of the address. A
user name may be text, and no output shows it.

A client follows a redirect only within the same scheme, host and port. The library
takes `Authorization` off a request that is redirected elsewhere, and leaves the
headers that Gemini and Gnani keys travel in, so a redirect could have carried such a
key to another host.

### 5. Pass-through is off, and is turned on twice

`/passthrough/<entry>/<the provider's own path>` sends a request on with the
provider's key in place of the app's. It is off until the owner turns it on for the
provider entry (`passthrough`) and for the app key. Keys written in `[server.auth]`
have no switch and may use it wherever the entry allows it, since only the owner can
write them.

### 6. Speech endpoints, unless the owner says all

A provider's key often opens the whole account: it can make new keys or delete
models. `passthrough = "speech"` reaches the speech endpoints and the list of models
only. `"all"` opens the rest, with a warning.

### 7. Counted, with no cost

A pass-through call is logged with its app, provider, endpoint, status, time and
size. Its cost is said to be not known. An estimate would need each provider's
answers read for what they bill, and would be wrong for what speakmux has no price of.

### 8. One place decides what leaves, by what is allowed

The provider's address is fixed, the path is put after it as text, and an address that
does not read back as exactly that is refused. A path that could be read another way
(`..`, `%2f`, `//`, `;`) is refused and not mended, since the provider's server may mend
it differently. Every header that some provider reads a key from is taken off before the
entry's own key is set, and so is any other header that repeats the app's key. Redirects
are neither followed nor passed on: the app's library would take the gateway key to
wherever they point.

### 9. An answer of a provider is a stranger at the gateway's address

The web page and the admin session live at the same address as `/passthrough/`. An answer
there loses its cookies, its CORS headers and its own policy, and gets one that runs no
script, so that a file an account holds cannot act for the owner who opens it.

## Consequences

- An app that has leave spends on the owner's account with no limit of speakmux's and no
  cost shown. The row says how often and how much was sent.
- Gemini makes speech and text at the same addresses. `"speech"` therefore lets an app chat
  with its models. The body would have to be read to tell the two apart, and Google's
  format changes too often for that; `check-config` says so instead.
- Live transcription follows the same proxies, because it opens its WebSocket with
  the adapter's client. The conformance kit checks that too.
- The download of local models can use `[network] proxy` through the same clients.
- One client for each proxy means one pool of connections for each, which is small.
- An update of the HTTP library may change its words for a proxy's failure. The test
  then fails, and until it is mended the message would be the general one.
- A provider that moves to another host and redirects there stops working until its
  address in speakmux is changed.
