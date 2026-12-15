#!/usr/bin/env bash
# Checks that the app version is ready to be released:
#   1. package.json, src-tauri/Cargo.toml and src-tauri/tauri.conf.json agree.
#   2. The tag v<version> does not exist yet on origin (each release needs a new version).
# Prints the version. In GitHub Actions it is also written to $GITHUB_OUTPUT as `version`.
#
# Usage: scripts/check-release-version.sh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

pkg=$(node -p 'require("./package.json").version')
conf=$(node -p 'require("./src-tauri/tauri.conf.json").version')
cargo=$(sed -n 's/^version = "\(.*\)"/\1/p' src-tauri/Cargo.toml | head -n 1)

fail() {
  # ::error:: shows the message as an annotation on the GitHub Actions run.
  echo "::error::$1" >&2
  exit 1
}

if [[ "$pkg" != "$conf" || "$pkg" != "$cargo" ]]; then
  fail "Version mismatch: package.json=$pkg, tauri.conf.json=$conf, Cargo.toml=$cargo. Set the same version in all three."
fi

if git ls-remote --exit-code --tags origin "refs/tags/v$pkg" >/dev/null 2>&1; then
  fail "v$pkg is already released. Bump the version in package.json, src-tauri/Cargo.toml and src-tauri/tauri.conf.json before merging into main."
fi

echo "$pkg"
if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
  echo "version=$pkg" >> "$GITHUB_OUTPUT"
fi
