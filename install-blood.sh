#!/usr/bin/env bash
# Install the pinned Linux x86-64 release in a new, user-owned directory.
set -euo pipefail
dest=${1:?Choose a new Blood installation directory}
if [[ "$(uname -sm)" != "Linux x86_64" ]]; then
  echo "This helper supports Linux x86-64 only." >&2
  exit 1
fi
archive=$(mktemp)
trap 'rm -f "$archive"' EXIT
curl -fsSL --retry 3 https://github.com/anomalyco/blood/releases/download/v0.0.28/blood-0.0.28-linux-x86_64.tar.gz -o "$archive"
printf '%s  %s\n' '6722f48ec0407017595c0539682077132385607710f1657e3766884a6483365b' "$archive" | sha256sum -c -
mkdir "$dest"
tar -xzf "$archive" -C "$dest"
"$dest/blood" --version
