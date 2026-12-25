#!/usr/bin/env bash
# Runs the two smallest models of this computer in a real gateway: one speaks
# a sentence, and the other writes it down. The models are downloaded, 340 MB,
# into a folder that is deleted at the end.
#
#   cargo xtask local-engine
#   cargo build --release -p speakmux --features local-speech
#   scripts/e2e/local-models.sh [the program]
#
# `--yes` agrees to the licences of the models, MIT and OpenRAIL-M:
# `speakmux model list` and docs/providers/local.md say what they ask.
set -euo pipefail

program=${1:-target/release/speakmux}
folder=$(mktemp -d)
config="$folder/config.toml"

speakmux() {
  "$program" "$@" --config "$config"
}

finish() {
  speakmux stop || true
  rm -rf "$folder"
}
trap finish EXIT

# The first request loads the model, which takes a slow computer a while.
cat > "$config" <<'TOML'
[server]
listen = "127.0.0.1:0"
direct_deadline_ms = 180000

[providers.local]
TOML

speakmux model get whisper-base --yes
speakmux model get supertonic-3 --yes
speakmux model list
speakmux start

speakmux say "The meeting starts tomorrow morning." \
  --out "$folder/said.wav" --model local/supertonic-3 --voice male-1
heard=$(speakmux transcribe "$folder/said.wav" --model local/whisper-base --language en)
echo "Heard: $heard"
grep -qi "meeting starts tomorrow morning" <<< "$heard"
