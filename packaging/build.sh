#!/usr/bin/env bash
# Builds speakmux for this computer as a release does, and packs it:
#
#   packaging/build.sh           with local speech
#   packaging/build.sh lite      without it, a third of the size
#
# The archive goes to packaging/out. It needs web/dist, from
# `cargo xtask web`, and THIRD-PARTY-LICENCES.txt of `cargo xtask licences` in
# packaging/licences-default or packaging/licences-lite.
set -euo pipefail
cd "$(dirname "$0")/.."

build=${1:-default}
case $build in
  default) name=speakmux features=(--features local-speech) ;;
  lite) name=speakmux-lite features=() ;;
  *) echo "the build is \"default\" or \"lite\", not \"$build\"" >&2; exit 2 ;;
esac

case $(uname -s) in
  Linux) system=linux ;;
  Darwin) system=macos ;;
  *) system=windows ;;
esac
case $(uname -m) in
  x86_64 | AMD64) processor=x64 ;;
  aarch64 | arm64 | ARM64) processor=arm64 ;;
  *) echo "speakmux is not built for $(uname -m)" >&2; exit 2 ;;
esac

licences=packaging/licences-$build/THIRD-PARTY-LICENCES.txt
for needed in web/dist/index.html "$licences"; do
  [ -f "$needed" ] || { echo "$needed is not there" >&2; exit 1; }
done

if [ "$build" = default ]; then
  cargo --locked xtask local-engine
fi
# An empty list of features is not one for the bash of macOS, so `+` asks.
cargo build --locked --profile dist --package speakmux ${features[@]+"${features[@]}"}

folder=$name-$system-$processor
rm -rf "packaging/out/$folder"
mkdir -p "packaging/out/$folder"
if [ $system = windows ]; then
  # The second program starts speakmux at sign-in, without a window.
  cp target/dist/speakmux.exe target/dist/speakmuxw.exe "packaging/out/$folder/"
else
  cp target/dist/speakmux "packaging/out/$folder/"
fi
cp LICENSE "$licences" "packaging/out/$folder/"
cp packaging/README.txt "packaging/out/$folder/README.txt"

cd packaging/out
if [ $system = windows ]; then
  rm -f "$folder.zip"
  7z a -bso0 "$folder.zip" "$folder"
  archive=$folder.zip
else
  tar -czf "$folder.tar.gz" "$folder"
  archive=$folder.tar.gz
fi
rm -rf "$folder"
echo "packaging/out/$archive, $(wc -c < "$archive" | tr -d ' ') bytes"
