#!/usr/bin/env bash
# Prepara un servidor SSH de pruebas en 127.0.0.1:2222 para las pruebas de integración.
#
# ⚠ Crea un usuario del sistema con contraseña y arranca un sshd.
#   Úsalo solo en CI o en una máquina virtual / contenedor desechable.
#
# Uso:  sudo scripts/test-sshd.sh [carpeta-de-claves]
# Después: scripts/test-integration.sh
set -euo pipefail

DIR="${1:-${BASTION_TEST_DIR:-$PWD/.test-ssh}}"
USER_NAME="${BASTION_TEST_USER:-tester}"
PASSWORD="${BASTION_TEST_PASSWORD:-Clave-de-prueba-1}"
PORT=2222

if [[ $EUID -ne 0 ]]; then
  echo "Necesita permisos de administrador: sudo $0" >&2
  exit 1
fi

MACOS=0
[[ "$(uname -s)" == "Darwin" ]] && MACOS=1

command -v sshd >/dev/null || command -v /usr/sbin/sshd >/dev/null || {
  echo "Instalando openssh-server…"
  apt-get update -qq && apt-get install -y -qq openssh-server
}

if ((MACOS)); then
  # macOS ships sshd; users are managed with sysadminctl / dscl.
  if id "$USER_NAME" >/dev/null 2>&1; then
    dscl . -passwd "/Users/$USER_NAME" "$PASSWORD"
  else
    sysadminctl -addUser "$USER_NAME" -password "$PASSWORD" -home "/Users/$USER_NAME"
    createhomedir -c -u "$USER_NAME" >/dev/null
  fi
  HOME_DIR=$(dscl . -read "/Users/$USER_NAME" NFSHomeDirectory | awk '{print $2}')
  # When Remote Login is limited to some users, macOS's sshd only accepts
  # members of com.apple.access_ssh and rejects everyone else, whatever the
  # auth method. Add the test user to that group if it exists.
  if dscl . -read /Groups/com.apple.access_ssh >/dev/null 2>&1; then
    dseditgroup -o edit -a "$USER_NAME" -t user com.apple.access_ssh
  fi
else
  id "$USER_NAME" >/dev/null 2>&1 || useradd -m -s /bin/bash "$USER_NAME"
  echo "$USER_NAME:$PASSWORD" | chpasswd
  HOME_DIR=$(getent passwd "$USER_NAME" | cut -d: -f6)
fi

rm -rf "$DIR" && mkdir -p "$DIR"
ssh-keygen -q -t ed25519 -N '' -f "$DIR/ed25519" -C bastion-ed25519
ssh-keygen -q -t rsa -b 3072 -m PEM -N '' -f "$DIR/aws.pem" -C bastion-aws   # formato clásico de AWS
ssh-keygen -q -t ed25519 -N 'frase secreta' -f "$DIR/protegida" -C bastion-protegida
ssh-keygen -q -t ed25519 -N '' -f "$DIR/hostkey" -C bastion-host

mkdir -p "$HOME_DIR/.ssh"
cat "$DIR/ed25519.pub" "$DIR/aws.pem.pub" "$DIR/protegida.pub" > "$HOME_DIR/.ssh/authorized_keys"
chown -R "$USER_NAME" "$HOME_DIR/.ssh"
chmod 700 "$HOME_DIR/.ssh" && chmod 600 "$HOME_DIR/.ssh/authorized_keys"

cat > "$DIR/sshd_config" <<EOF
Port $PORT
ListenAddress 127.0.0.1
HostKey $DIR/hostkey
PidFile $DIR/sshd.pid
PubkeyAuthentication yes
PasswordAuthentication yes
KbdInteractiveAuthentication no
UsePAM yes
AllowTcpForwarding yes
StrictModes no
LogLevel VERBOSE
EOF

[[ -f "$DIR/sshd.pid" ]] && kill "$(cat "$DIR/sshd.pid")" 2>/dev/null || true
((MACOS)) || mkdir -p /run/sshd   # privilege separation directory (Linux only)
/usr/sbin/sshd -f "$DIR/sshd_config" -E "$DIR/sshd.log"

# Las pruebas leen las claves como el usuario normal.
if [[ -n "${SUDO_USER:-}" ]]; then chown -R "$SUDO_USER" "$DIR"; fi
chmod 644 "$DIR"/*.pub "$DIR/sshd_config"

echo "sshd de pruebas listo en 127.0.0.1:$PORT (usuario $USER_NAME)"
echo "Claves en: $DIR"
echo "Ahora ejecuta: BASTION_TEST_DIR=$DIR scripts/test-integration.sh"
