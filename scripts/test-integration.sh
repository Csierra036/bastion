#!/usr/bin/env bash
# Runs the integration tests (real SSH + encrypted vault with the keyring).
# Needs the sshd from scripts/test-sshd.sh and, on Linux, gnome-keyring and dbus.
#
# If you already have a desktop session with an unlocked keyring, the tests use
# that keyring. Otherwise (CI, SSH, container) a temporary one is started.
set -euo pipefail

export BASTION_TEST_DIR="${BASTION_TEST_DIR:-$PWD/.test-ssh}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

# generate_context! needs the built frontend folder to exist.
mkdir -p "$ROOT/dist"
[[ -f "$ROOT/dist/index.html" ]] || echo '<!doctype html><title>Bastión</title>' > "$ROOT/dist/index.html"

run_tests() {
  cd "$ROOT/src-tauri"
  cargo test --lib -- --ignored --test-threads=1
}

if [[ "$(uname -s)" == "Darwin" ]]; then
  # macOS: the tests use the user's login Keychain, which is already unlocked.
  run_tests
elif [[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" && -z "${BASTION_FRESH_KEYRING:-}" ]]; then
  run_tests
else
  export -f run_tests
  export ROOT
  # Temporary, isolated keyring: leaves the user's alone and always starts empty.
  XDG_DATA_HOME="$(mktemp -d)"
  # Without a desktop session there is no XDG_RUNTIME_DIR, and gnome-keyring
  # tries to create its socket in ~/.cache, which may not exist in a container.
  XDG_RUNTIME_DIR="$(mktemp -d)"
  chmod 700 "$XDG_RUNTIME_DIR"
  export XDG_DATA_HOME XDG_RUNTIME_DIR
  trap 'rm -rf "$XDG_DATA_HOME" "$XDG_RUNTIME_DIR"' EXIT
  dbus-run-session -- bash -c '
    mkdir -p "$XDG_DATA_HOME/keyrings"
    eval "$(printf "tests" | gnome-keyring-daemon --replace --daemonize --unlock --components=secrets 2>/dev/null)"
    run_tests
  '
fi
