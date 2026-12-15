#!/usr/bin/env bash
# Installs what is needed to build Bastión on Linux, depending on the distribution.
# Useful for development; CI uses it to test on several distributions.
#
# Usage:  sudo scripts/install-linux-deps.sh [--tests]
#   --tests  adds what the integration tests need
#            (SSH server, gnome-keyring and dbus).
set -euo pipefail

TESTS=0
[[ "${1:-}" == "--tests" ]] && TESTS=1

if [[ $EUID -ne 0 ]]; then
  echo "Needs administrator rights: sudo $0 $*" >&2
  exit 1
fi

. /etc/os-release
FAMILY=" ${ID} ${ID_LIKE:-} "

case "$FAMILY" in
  *" debian "* | *" ubuntu "*)
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    apt-get install -y -qq build-essential pkg-config curl wget file git ca-certificates \
      libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev \
      libssl-dev libdbus-1-dev
    ((TESTS)) && apt-get install -y -qq openssh-server openssh-client gnome-keyring dbus-daemon dbus-x11 passwd
    ;;
  *" fedora "* | *" rhel "*)
    dnf install -y gcc gcc-c++ make pkgconf-pkg-config curl wget file git \
      webkit2gtk4.1-devel gtk3-devel librsvg2-devel libappindicator-gtk3-devel \
      openssl-devel dbus-devel
    ((TESTS)) && dnf install -y openssh-server openssh-clients gnome-keyring dbus-daemon shadow-utils
    ;;
  *" arch "*)
    pacman -Syu --noconfirm --needed base-devel curl wget file git \
      webkit2gtk-4.1 gtk3 librsvg libappindicator-gtk3 openssl dbus
    ((TESTS)) && pacman -S --noconfirm --needed openssh gnome-keyring
    ;;
  *" suse "* | *" opensuse "*)
    zypper --non-interactive refresh
    # openSUSE often renames the WebKitGTK packages: ask for them by their
    # pkg-config name, which does not change. appindicator is only needed to
    # run the app (it is loaded at runtime), not to build it.
    zypper --non-interactive install -y gcc gcc-c++ make pkg-config curl wget file git \
      'pkgconfig(webkit2gtk-4.1)' 'pkgconfig(gtk+-3.0)' 'pkgconfig(librsvg-2.0)' \
      'pkgconfig(openssl)' 'pkgconfig(dbus-1)'
    ((TESTS)) && zypper --non-interactive install -y openssh-server openssh-clients gnome-keyring dbus-1 shadow
    ;;
  *)
    echo "Unrecognized distribution: $ID. Install the equivalent of these by hand:" >&2
    echo "  webkit2gtk-4.1, gtk3, librsvg, libappindicator-gtk3, openssl, dbus (with development headers)" >&2
    exit 1
    ;;
esac

echo "Dependencies installed for $PRETTY_NAME"
