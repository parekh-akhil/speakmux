#!/usr/bin/env bash
# Builds the Docker image from the Linux archives in packaging/out:
#
#   packaging/docker/build.sh amd64 --tag speakmux --load
#   packaging/docker/build.sh amd64,arm64 --tag ghcr.io/... --push
#
# What follows the processors goes to `docker buildx build`.
set -euo pipefail
cd "$(dirname "$0")"

processors=$1
shift
platforms=
for processor in ${processors//,/ }; do
  case $processor in
    amd64) archive=speakmux-linux-x64 ;;
    arm64) archive=speakmux-linux-arm64 ;;
    *) echo "there is no image for $processor" >&2; exit 2 ;;
  esac
  rm -rf "./$processor"
  mkdir "$processor"
  tar -xzf "../out/$archive.tar.gz" -C "$processor" --strip-components 1
  platforms=${platforms:+$platforms,}linux/$processor
done
docker buildx build --platform "$platforms" "$@" .
