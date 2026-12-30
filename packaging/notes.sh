#!/usr/bin/env bash
# Prints what CHANGELOG.md says of a version, for the page of its release:
#
#   packaging/notes.sh 0.1.0
set -euo pipefail
cd "$(dirname "$0")/.."

version=$1
notes=$(awk -v heading="## [$version]" '
  index($0, "## [") == 1 { inside = index($0, heading) == 1; next }
  inside && !/^\[[^]]*\]: / { print }
' CHANGELOG.md | awk '
  # A release page breaks the line where its text does, so a paragraph or an
  # item becomes one line.
  /^[[:space:]]*$/ || /^#/ || /^- / { if (line != "") print line; line = "" }
  /^[[:space:]]*$/ { print ""; next }
  /^#/ { print; next }
  { sub(/^[[:space:]]+/, ""); line = line == "" ? $0 : line " " $0 }
  END { if (line != "") print line }
')
if [ -z "${notes//[[:space:]]/}" ]; then
  echo "CHANGELOG.md has no section for $version" >&2
  exit 1
fi
docs=https://github.com/parekh-akhil/speakmux/blob/v$version/docs
cat << TEXT
**[How to install it]($docs/install.md)**, or [with Docker]($docs/docker.md). \`SHA256SUMS\` has the checksum of each file.
The \`lite\` files leave out speech models on your own computer and are a third of the size.
On a Mac, a file that a browser downloaded has to be [allowed first]($docs/install.md#macos); one from \`curl\` does not.
$notes
TEXT
