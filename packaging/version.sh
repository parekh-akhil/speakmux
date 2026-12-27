#!/usr/bin/env bash
# Prints `version=0.1.0`, the version in Cargo.toml. Given a tag such as
# refs/tags/v0.1.0, it fails when the tag is another version or the changelog
# has no section for it.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
case ${1:-} in
  refs/tags/v*)
    tag=${1#refs/tags/v}
    if [ "$tag" != "$version" ]; then
      echo "the tag is v$tag, and Cargo.toml has version $version" >&2
      exit 1
    fi
    packaging/notes.sh "$version" > /dev/null
    ;;
esac
echo "version=$version"
