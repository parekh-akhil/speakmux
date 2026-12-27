#!/usr/bin/env bash
# Tries an image as docs/docker.md says to use it: starts it with a new volume,
# waits until it is healthy, asks it for its page, chooses the admin password
# with the link in its log, and does it all again after a restart.
#
#   packaging/docker/try.sh speakmux
set -euo pipefail

image=$1
name=speakmux-try-$$

finish() {
  docker rm --force "$name" > /dev/null 2>&1 || true
  docker volume rm "$name" > /dev/null 2>&1 || true
}
trap finish EXIT

fail() {
  echo "$1" >&2
  docker logs "$name" >&2
  exit 1
}

# Waits until the gateway answers, and sets `url`.
answers() {
  url=http://$(docker port "$name" 8080/tcp | head -n 1)
  for _ in $(seq 50); do
    if curl -sf "$url/health" > /dev/null; then return; fi
    sleep 0.2
  done
  fail "it does not answer"
}

docker run --detach --name "$name" --publish 127.0.0.1::8080 --volume "$name:/data" "$image" > /dev/null
answers
curl -sSf "$url/" | grep -q '<div id="root">' || fail "it has no web page"
docker exec "$name" speakmux --version
docker exec "$name" speakmux status
docker exec "$name" speakmux provider add local

code=$(docker logs "$name" 2>&1 | sed -n 's/.*#code=\([0-9a-f]*\).*/\1/p')
[ -n "$code" ] || fail "its log has no link to choose the admin password"
chosen=$(curl -s -o /dev/null -w '%{http_code}' "$url/admin/api/setup" \
  -H 'X-Speakmux-Request: 1' -H "Origin: $url" -H 'Content-Type: application/json' \
  -d "{\"code\":\"$code\",\"password\":\"a password for this try\"}")
[[ $chosen == 2* ]] || fail "the admin password could not be chosen: $chosen"

docker restart "$name" > /dev/null
answers
docker exec "$name" speakmux provider list | grep -q '^local' || fail "the settings are gone after a restart"
if docker logs "$name" 2>&1 | grep -c '#code=' | grep -qv '^1$'; then
  fail "the admin password is gone after a restart"
fi
docker stop "$name" > /dev/null
[ "$(docker inspect --format '{{.State.ExitCode}}' "$name")" = 0 ] || fail "it did not stop in order"
echo "It works: $image"
