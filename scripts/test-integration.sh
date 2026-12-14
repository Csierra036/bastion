#!/usr/bin/env bash
# Ejecuta las pruebas de integración (SSH real + almacén cifrado con el llavero).
# Requiere el sshd de scripts/test-sshd.sh y, en Linux, gnome-keyring y dbus.
#
# Si ya tienes una sesión de escritorio con el llavero desbloqueado, las pruebas
# usan ese llavero. Si no (CI, SSH, contenedor), se arranca uno temporal.
set -euo pipefail

export BASTION_TEST_DIR="${BASTION_TEST_DIR:-$PWD/.test-ssh}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

# generate_context! necesita que exista la carpeta del frontend compilado.
mkdir -p "$ROOT/dist"
[[ -f "$ROOT/dist/index.html" ]] || echo '<!doctype html><title>Bastión</title>' > "$ROOT/dist/index.html"

run_tests() {
  cd "$ROOT/src-tauri"
  cargo test --lib -- --ignored --test-threads=1
}

if [[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" && -z "${BASTION_FRESH_KEYRING:-}" ]]; then
  run_tests
else
  export -f run_tests
  export ROOT
  # Llavero temporal y aislado: no toca el del usuario y siempre empieza vacío.
  XDG_DATA_HOME="$(mktemp -d)"
  export XDG_DATA_HOME
  trap 'rm -rf "$XDG_DATA_HOME"' EXIT
  dbus-run-session -- bash -c '
    mkdir -p "$XDG_DATA_HOME/keyrings"
    eval "$(printf "pruebas" | gnome-keyring-daemon --replace --daemonize --unlock --components=secrets 2>/dev/null)"
    run_tests
  '
fi
