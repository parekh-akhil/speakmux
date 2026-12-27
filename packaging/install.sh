#!/bin/sh
# Installs speakmux on Linux and macOS, or puts a new version in place of an
# old one:
#
#   curl -fsSL https://github.com/parekh-akhil/speakmux/releases/latest/download/install.sh | sh
#
# It takes the file for this system from the page of the release, compares its
# checksum, and copies one program to ~/.local/bin. It asks for no password and
# changes no other file: your settings in ~/.speakmux stay as they are.
#
# What can be set, before the `sh`:
#
#   SPEAKMUX_VERSION=0.1.0   that version, in place of the latest one
#   SPEAKMUX_LITE=1          the smaller build, without speech models of its own
#   SPEAKMUX_BIN=/some/bin   the folder for the program
#   SPEAKMUX_DOWNLOAD=url    the address of a folder with the files of a release
#
# To remove it: speakmux autostart off; speakmux stop; rm ~/.local/bin/speakmux
set -eu

releases=https://github.com/parekh-akhil/speakmux/releases

fail() {
  echo "speakmux was not installed: $1" >&2
  exit 1
}

has() {
  command -v "$1" > /dev/null 2>&1
}

# The name of the system in the names of the files.
system() {
  processor=$(uname -m)
  case $(uname -s) in
    Linux)
      name=linux
      if ldd --version 2>&1 | grep -qi musl; then
        fail "it needs glibc, which this system does not have. Its Docker image runs here"
      fi
      ;;
    Darwin)
      name=macos
      # A terminal under Rosetta calls an Apple processor x86_64.
      if [ "$(sysctl -n hw.optional.arm64 2> /dev/null || true)" = 1 ]; then processor=arm64; fi
      ;;
    *) fail "this script is for Linux and macOS. For Windows see $releases" ;;
  esac
  case $processor in
    x86_64 | amd64) echo "$name-x64" ;;
    aarch64 | arm64) echo "$name-arm64" ;;
    *) fail "there is no build for the processor $processor" ;;
  esac
}

download() {
  if has curl; then
    curl -fsSL --retry 3 "$1" -o "$2"
  elif has wget; then
    wget -q "$1" -O "$2"
  else
    fail "it needs curl or wget to download"
  fi || fail "$1 could not be downloaded"
}

checksum() {
  if has sha256sum; then
    sha256sum "$1"
  elif has shasum; then
    shasum -a 256 "$1"
  else
    fail "it needs sha256sum or shasum to check the download"
  fi | cut -d ' ' -f 1
}

main() {
  has tar || fail "it needs tar to unpack the download"
  build=speakmux
  if [ "${SPEAKMUX_LITE:-}" = 1 ]; then build=speakmux-lite; fi
  target=$(system)
  folder=$build-$target
  if [ -n "${SPEAKMUX_DOWNLOAD:-}" ]; then
    from=$SPEAKMUX_DOWNLOAD
  elif [ -n "${SPEAKMUX_VERSION:-}" ]; then
    from=$releases/download/v${SPEAKMUX_VERSION#v}
  else
    from=$releases/latest/download
  fi
  bin=${SPEAKMUX_BIN:-$HOME/.local/bin}

  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  echo "Downloading $folder.tar.gz"
  download "$from/SHA256SUMS" "$work/SHA256SUMS"
  download "$from/$folder.tar.gz" "$work/$folder.tar.gz"
  expected=$(awk -v file="$folder.tar.gz" '$2 == file { print $1 }' "$work/SHA256SUMS")
  [ -n "$expected" ] || fail "the release has no checksum for $folder.tar.gz"
  [ "$(checksum "$work/$folder.tar.gz")" = "$expected" ] ||
    fail "the download is not the file of the release: its checksum is another one"

  tar -xzf "$work/$folder.tar.gz" -C "$work"
  "$work/$folder/speakmux" --version > "$work/version" ||
    fail "the program does not run on this system"
  mkdir -p "$bin" || fail "the folder $bin could not be made"
  # Next to the old one and then in its place, since that one may be running.
  cp "$work/$folder/speakmux" "$bin/.speakmux.new" || fail "$bin cannot be written to"
  mv "$bin/.speakmux.new" "$bin/speakmux"
  echo "$(head -n 1 "$work/version") is in $bin"

  first=$(command -v speakmux || true)
  if [ "$first" = "$bin/speakmux" ]; then
    program=speakmux
  else
    program=$bin/speakmux
    if [ -n "$first" ]; then
      echo "Your terminal still finds another one first: $first"
    else
      # shellcheck disable=SC2016
      printf 'To type just speakmux, add this line to the file your shell reads, such as ~/.profile or ~/.zshrc:\n\n    export PATH="%s:$PATH"\n' "$bin"
    fi
  fi
  if "$bin/speakmux" status > /dev/null 2>&1; then
    printf '\nThe gateway still runs the old version. To change to the new one:\n\n    %s restart\n' "$program"
  else
    printf '\nTo set it up:\n\n    %s setup\n' "$program"
  fi
}

# At the end, so that half a download of this script does nothing.
main
