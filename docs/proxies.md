# Outbound proxies

A proxy stands between the gateway and the providers: the gateway asks it, and it asks the provider. You
need one when your network lets nothing out directly, or when a provider should see another address than
yours. This page is about calls that leave the gateway. For a proxy in front of the gateway, which your
apps call, see [Before you expose the gateway to a
network](configuration.md#before-you-expose-the-gateway-to-a-network).

You can set proxies on the web page, with the commands or in `config.toml`: all three write the same file.
The reasons for the rules are in [decision record 0017](adr/0017-proxies-and-pass-through.md).

## Send everything through one proxy

On the web page, open **Services** and go to **Proxies**: choose **Add a proxy**, then pick it under
**Call every service**. Or use the commands, which ask for the password and do not show it:

```sh
speakmux proxy add office --url http://proxy.example:3128 --username speakmux
speakmux proxy use office
speakmux provider test groq
```

The test of a key costs nothing and goes the way the key's calls go. A gateway that runs uses the change
at once. In the file, the same is:

```toml
[proxies.office]
url = "http://proxy.example:3128"
username = "speakmux"
password = "secret:OFFICE_PROXY_PASSWORD"

[network]
proxy = "office"
```

Put the password in `secrets.toml`, next to `config.toml`, as a line `OFFICE_PROXY_PASSWORD = "..."`, or
write `env:NAME` to read it from an environment variable. Leave `username` and `password` out for a
proxy that asks for neither.

After you write the file by hand, check it and make the gateway read it, with `speakmux check-config`
and `speakmux restart`.

## Use another proxy, or none, for one provider or key

On the web page, **Choose a proxy** of a service sets its way and, when it has several keys, the way of
each. With the commands:

```sh
speakmux proxy use direct --provider groq
speakmux proxy use office --provider deepgram
speakmux proxy use paris --provider deepgram --key DEEPGRAM_KEY_2
speakmux proxy use --reset --provider groq        # back to what every provider goes by
```

To add a provider that can only be reached through a proxy, name the proxy with the key, so that the test
goes through it too: `speakmux provider add groq --proxy office`. **Add a service** on the page asks the
same once there is a proxy. In the file:

```toml
[providers.groq]
credentials = ["secret:GROQ_KEY"]
proxy = "direct"

[providers.deepgram]
credentials = ["secret:DEEPGRAM_KEY", "secret:DEEPGRAM_KEY_2"]
proxy = "office"
key_proxies = { "secret:DEEPGRAM_KEY_2" = "paris" }
```

The first of these that says something decides:

1. `key_proxies` of the provider entry, for that key.
2. `proxy` of the provider entry.
3. `proxy` of `[network]`. A server on this computer (a `base_url` on `127.0.0.1`, `::1` or `localhost`)
   skips this one and is called directly.
4. The proxy that the environment names, if any.

`"direct"` means no proxy, whatever the later ones say.

Everything the gateway asks a provider goes that way: speech and transcription, streamed speech, live
transcription, lists of voices and models, the test of a key, and what Deepgram billed. What OpenAI billed
by day is read with a key of its own, so it follows `proxy` of
[`[billing.openai]`](configuration.md#billingopenai), or else `[network]`.

## The kinds of proxy

| `url` starts with | What it is |
| --- | --- |
| `http://` | An HTTP proxy. A provider at an `https://` address, as all the built-in ones are, is reached through a tunnel (`CONNECT`): the proxy sees the provider's host and not the key, the text or the audio |
| `https://` | The same, and the way to the proxy itself is encrypted too, the password included |
| `socks5://` | A SOCKS5 proxy, with or without a user name and password. The proxy sees the same |

With every kind, the proxy looks up the provider's host name, so the network's own name server is not
asked. SOCKS4 is not supported, and neither are automatic configuration files (PAC) and lists of proxies
that take turns.

Two things are not hidden, and `speakmux check-config` warns of both:

- The password of an `http://` or `socks5://` proxy crosses the network to it unencrypted.
- A provider of your own at an `http://` address is reached without a tunnel or encryption, so the proxy
  can read its key and the speech.

A proxy that opens encrypted connections to look into them, as some companies' do, works when its
certificate is one that the computer trusts: the gateway uses the system's list.

## The proxy of the environment

While nothing in the file names a proxy, the usual variables count, as they did before proxies could be
set: `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` and the exceptions in `NO_PROXY`. `speakmux check-config`
lists which of them are set where it runs.

The gateway sees the variables of the place it was started from. One that runs in the background may not
have those of your terminal, so name the proxy in the file for it. A proxy named in the file is used
whatever the variables say, `NO_PROXY` included. To ignore them and use no proxy, write
`proxy = "direct"` under `[network]`.

## When a proxy fails

The gateway never goes around a proxy that fails: the call fails as one to a provider that cannot be
reached does, and the chain moves on to its next target. The test of a key says what happened:

| Message | What to check |
| --- | --- |
| `could not connect to the proxy` | The host and port of `url`, and whether the proxy runs |
| `the proxy refused the user name or password` | `username` and `password` |
| `the proxy could not connect to the provider` | Whether the proxy lets this provider through |
| `could not connect to the provider through the proxy` | Any of these: a SOCKS5 proxy does not say which |

A wrong password of a proxy is never taken for a wrong key of a provider. After you change a proxy and the
gateway reads the file again, the keys that leave through it are tried again at once.

## Change or remove a proxy

`speakmux proxy list` shows the proxies and what goes through them. **Change** on the web page sets another
address, or another user name and password, and keeps what you do not change. A proxy that something still
uses is not removed, and you are told what uses it. Its password stays in `secrets.toml`.

## What is kept secret

The password is read once, at the start or when the file is read again, and is never shown or logged. A
user name is not shown either, by the web page, the commands or `check-config`, because some proxy services
put a customer number in it; it can also be written `secret:NAME` or `env:NAME`. A `url` with a user name or
a password in it is refused, and the error does not repeat it.
