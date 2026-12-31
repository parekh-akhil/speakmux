#!/usr/bin/env bash
# Runs the smallest models of this computer in a real gateway: two speak a
# sentence, and another writes it down. The models are downloaded, 350 MB,
# into a folder that is deleted at the end.
#
#   cargo xtask local-engine
#   cargo build --release -p speakmux --features local-speech
#   scripts/e2e/local-models.sh [the program]
#
# `--yes` agrees to the licences of the models, MIT, OpenRAIL-M
# and Apache-2.0:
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
speakmux model get paradee-1.3 --yes
speakmux model list
speakmux start

for speaker in "supertonic-3 male-1" "paradee-1.3 af_heart"; do
  read -r model voice <<< "$speaker"
  speakmux say "The meeting starts tomorrow morning." \
    --out "$folder/said.wav" --model "local/$model" --voice "$voice"
  heard=$(speakmux transcribe "$folder/said.wav" --model local/whisper-base --language en)
  echo "Heard from $model: $heard"
  grep -qi "meeting starts tomorrow morning" <<< "$heard"
done
