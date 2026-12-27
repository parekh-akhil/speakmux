#!/usr/bin/env bash
# Tries a packed release as a new user would, without a key and without a
# network: unpacks it, sets it up, starts it, asks it for its page and its
# status, and stops it.
#
#   packaging/try.sh packaging/out/speakmux-linux-x64.tar.gz [the version it should have]
set -euo pipefail

archive=$1
version=${2:-}
folder=$(mktemp -d)
export SPEAKMUX_HOME=$folder/home

case $archive in
  *.zip)
    from=$(cd "$(dirname "$archive")" && pwd)/$(basename "$archive")
    # The bash of Windows has no unzip.
    (cd "$folder" && if command -v unzip > /dev/null; then unzip -q "$from"; else 7z x -bso0 "$from"; fi)
    ;;
  *) tar -xzf "$archive" -C "$folder" ;;
esac
unpacked=$folder/$(basename "$archive" | sed 's/\.zip$//; s/\.tar\.gz$//')
program=$unpacked/speakmux

finish() {
  "$program" stop > /dev/null 2>&1 || true
  rm -rf "$folder"
}
trap finish EXIT

fail() {
  echo "$1" >&2
  exit 1
}

for file in LICENSE THIRD-PARTY-LICENCES.txt README.txt; do
  [ -s "$unpacked/$file" ] || fail "$file is not in the archive"
done

said=$("$program" --version)
echo "$said"
[ -z "$version" ] || grep -qx "speakmux $version" <<< "$said" || fail "it is not version $version"
case $archive in
  *lite*) ! grep -q sherpa-onnx <<< "$said" || fail "the lite build has the speech library" ;;
  *) grep -q sherpa-onnx <<< "$said" || fail "the speech library is not in it" ;;
esac

# A provider that needs no network: the models of this computer, or a server
# that nobody asks anything.
case $archive in
  *lite*)
    echo no-key | "$program" provider add openai_compatible --name server --key-stdin --untested \
      --base-url http://127.0.0.1:9/v1 --stt-model whisper-small
    "$program" setup --yes --app my-app
    ;;
  *) "$program" setup --yes --provider local --app my-app ;;
esac
"$program" status
url=$("$program" status --json | sed -n 's/^ *"url": "\(.*\)",*$/\1/p')
[ -n "$url" ] || fail "status names no address"
if command -v curl > /dev/null; then
  curl -sSf "$url/health"
  echo
  curl -sSf "$url/" | grep -q '<div id="root">' || fail "the web page is not in it"
fi
"$program" stop
echo "It works: $archive"
