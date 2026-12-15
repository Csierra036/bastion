#!/usr/bin/env bash
# Sets up a test SSH server on 127.0.0.1:2222 for the integration tests.
#
# ⚠ Creates a system user with a password and starts an sshd.
#   Only use it in CI or in a disposable virtual machine / container.
#
# Usage:  sudo scripts/test-sshd.sh [keys-folder]
# Then:   scripts/test-integration.sh
set -euo pipefail

DIR="${1:-${BASTION_TEST_DIR:-$PWD/.test-ssh}}"
USER_NAME="${BASTION_TEST_USER:-tester}"
PASSWORD="${BASTION_TEST_PASSWORD:-Test-password-1}"
PORT=2222

if [[ $EUID -ne 0 ]]; then
  echo "Needs administrator rights: sudo $0" >&2
  exit 1
fi

MACOS=0
[[ "$(uname -s)" == "Darwin" ]] && MACOS=1

command -v sshd >/dev/null || command -v /usr/sbin/sshd >/dev/null || {
  echo "Installing openssh-server…"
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
ssh-keygen -q -t rsa -b 3072 -m PEM -N '' -f "$DIR/aws.pem" -C bastion-aws   # classic AWS format
ssh-keygen -q -t ed25519 -N 'secret passphrase' -f "$DIR/protected" -C bastion-protected
ssh-keygen -q -t ed25519 -N '' -f "$DIR/hostkey" -C bastion-host

mkdir -p "$HOME_DIR/.ssh"
cat "$DIR/ed25519.pub" "$DIR/aws.pem.pub" "$DIR/protected.pub" > "$HOME_DIR/.ssh/authorized_keys"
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

# The tests read the keys as the regular user.
if [[ -n "${SUDO_USER:-}" ]]; then chown -R "$SUDO_USER" "$DIR"; fi
chmod 644 "$DIR"/*.pub "$DIR/sshd_config"

echo "Test sshd ready on 127.0.0.1:$PORT (user $USER_NAME)"
echo "Keys in: $DIR"
echo "Now run: BASTION_TEST_DIR=$DIR scripts/test-integration.sh"
