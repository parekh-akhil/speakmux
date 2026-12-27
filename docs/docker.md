# speakmux in Docker

The image `ghcr.io/parekh-akhil/speakmux` has the program of the release, with the web page and with speech
models on your own computer. It is made for `linux/amd64` and `linux/arm64`.

```sh
docker run --detach --name speakmux --restart unless-stopped \
  --publish 127.0.0.1:8080:8080 --volume speakmux:/data \
  ghcr.io/parekh-akhil/speakmux
docker logs speakmux
```

The log has a link to choose an admin password. Open it in a browser on the same computer, in Chrome, Edge or
Firefox: Safari does not keep the sign-in at an `http` address in this set-up. Then add a provider under
**Services**, a route under **Routes** and a key for your app under **Access keys**.

Or do it in a terminal:

```sh
docker exec -it speakmux speakmux setup
```

Your app uses `http://127.0.0.1:8080/v1` as its base URL.

## What it keeps

Everything is in the volume at `/data`: `config.toml`, `secrets.toml` with the keys of your providers,
`speakmux.db` with the usage log, and the models. Without `--volume` it is gone when the container is removed.

Every command works in the container, such as `docker exec speakmux speakmux status`. Three differ, because Docker
starts and stops the gateway:

| In place of | Use |
| --- | --- |
| `speakmux start`, `speakmux stop` | `docker start speakmux`, `docker stop speakmux` |
| `speakmux restart` | `docker restart speakmux` |
| `speakmux logs` | `docker logs speakmux` |

## Docker Compose, with keys from the environment

```yaml
services:
  speakmux:
    image: ghcr.io/parekh-akhil/speakmux
    restart: unless-stopped
    ports:
      - "127.0.0.1:8080:8080"
    environment:
      SPEAKMUX_GATEWAY_KEY: ${SPEAKMUX_GATEWAY_KEY}
      GROQ_API_KEY: ${GROQ_API_KEY}
    volumes:
      - speakmux:/data
      - ./config.toml:/data/config.toml:ro
volumes:
  speakmux:
```

with a `config.toml` of your own next to it:

```toml
[server]
listen = "0.0.0.0:8080"

[server.auth]
keys = ["env:SPEAKMUX_GATEWAY_KEY"]

[admin]
allow_remote = true

[providers.groq]
credentials = ["env:GROQ_API_KEY"]

[chains.default-stt]
kind = "stt"
deadline_ms = 30000

[[chains.default-stt.steps]]
targets = ["groq/whisper-large-v3-turbo", "groq/whisper-large-v3"]
```

Mounted read-only like this, the file is the only place to change settings, and the web page shows them without
changing them. [configuration.md](configuration.md) describes every setting.

## Who can reach it

`--publish 127.0.0.1:8080:8080` lets only programs on the same computer reach it. `--publish 8080:8080` opens it
to your network, over HTTP without encryption: read
[Before you expose the gateway to a network](configuration.md#before-you-expose-the-gateway-to-a-network) first, and
put a proxy with HTTPS in front of it. The admin pages then stay closed to a browser that comes without HTTPS.

Another container reaches it by name, `http://speakmux:8080/v1`, when both are in one Docker network. No port has to be published
for that.

To reach a server on the computer itself, such as an OpenAI-compatible one, from the container, its address is
`host.docker.internal` on Docker Desktop. On Linux, add `--add-host host.docker.internal:host-gateway`.

## Update

```sh
docker pull ghcr.io/parekh-akhil/speakmux
docker rm --force speakmux
```

and run the first command of this page again. The volume keeps your settings. Tags are `latest`, a version such as
`0.1.0`, and `0.1` for the newest of that line. Back up the volume before a new version: it may change
`speakmux.db` so that an older one cannot read it any more.
