# Bastión — SSH connection manager

A desktop app for **Windows, macOS and Linux** that organizes your SSH connections
into groups and opens them in tabs, like a browser. It runs **100% locally**:
no server, no API, no account. The only network traffic is the SSH connections
you open yourself.

Built with **Tauri 2**: a **Rust** core and a **TypeScript + HTML/CSS** UI,
with **xterm.js** as the terminal.

![Bastión with two sessions in split view](docs/screenshot.png)

## Features

- Grouped servers (Production, Staging, Client…), searchable by name, IP, user or tag.
- Authentication with a **.pem file** (AWS RSA, ed25519, ECDSA; with or without a passphrase), **password** or **SSH agent** (ssh-agent on Linux, the OpenSSH agent on Windows).
- **Jump host** (bastion), just like `ssh -J`.
- Several sessions at once in **tabs**: drag to reorder, middle-click to close, **split view** with two sessions.
- **Encrypted key vault**: the .pem is stored encrypted (XChaCha20-Poly1305) and the master key lives in the system keyring. Key contents never reach the UI.
- Server **fingerprint verification**: asked the first time; if the fingerprint changes later, the connection is blocked.
- **Configurable typography**: a scrollable, searchable list of every installed font, a monospace filter, size, line height and weight. Defaults: **Inter** (UI) and **JetBrains Mono** (terminal), bundled with the app.

## Development requirements

Common: [Rust](https://rustup.rs) (stable) and [Node.js](https://nodejs.org) 20 or later.

**Windows 10/11**
- *Microsoft C++ Build Tools* ("Desktop development with C++" workload).
- WebView2 already ships with (up-to-date) Windows 10 and 11.

**macOS 10.15 or later**
- Xcode command line tools: `xcode-select --install`.
- The macOS Keychain and WebKit already ship with the system.

**Linux** (Debian, Ubuntu, Fedora, Arch, openSUSE and derivatives)
```bash
sudo scripts/install-linux-deps.sh            # add --tests for the integration tests
```
The script detects the distribution and installs WebKitGTK 4.1, GTK 3, librsvg,
appindicator, OpenSSL and dbus with its package manager (apt, dnf, pacman or zypper).
CI builds and runs every test on Ubuntu, Debian, Fedora, Arch and openSUSE.
The key vault needs an unlocked system keyring (GNOME Keyring or KWallet).
Desktop Ubuntu already has one.

## Usage

```bash
npm install
npm run tauri dev      # opens the app in development mode (reloads on save)
npm run tauri build    # builds the installers
```

The installers are created in `src-tauri/target/release/bundle/`:
- Windows: `.msi` and `.exe` (NSIS)
- macOS: `.app` and `.dmg`
- Linux: `.deb`, `.AppImage` and `.rpm`

Each system is built on that same system (the `.msi` on Windows, the `.deb` on Linux).
To build both automatically you can use GitHub Actions with `tauri-apps/tauri-action`.

## Shortcuts

Shortcuts use **Shift** so they don't clash with the terminal's (in bash, Ctrl+W deletes a word and Ctrl+K deletes to the end of the line).
On **macOS**, **⌘** replaces Ctrl (⌘⇧T, ⌘⇧W…), ⌘1…⌘9 replaces Alt+1…9 and
⌘+click replaces Ctrl+click. Ctrl+Tab stays the same. ⌘C and ⌘V also copy and paste in the terminal.

| Shortcut | Action |
|---|---|
| Ctrl+Shift+T | New tab |
| Ctrl+Shift+W | Close tab |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab |
| Alt+1 … Alt+9 | Go to tab N |
| Ctrl+Shift+D | Split view |
| Ctrl+Shift+K | Search servers |
| Ctrl+Shift+N | New connection |
| Ctrl+Shift+C / Ctrl+Shift+V | Copy / paste in the terminal |
| Ctrl+click on a server | Open another session to the same server |
| R (closed session) | Reconnect |

## Where data is stored

| What | Linux | Windows | macOS |
|---|---|---|---|
| Servers, groups and settings | `~/.config/dev.bastion.ssh/bastion.json` | `%APPDATA%\dev.bastion.ssh\bastion.json` | `~/Library/Application Support/dev.bastion.ssh/bastion.json` |
| .pem keys (encrypted) | `~/.local/share/dev.bastion.ssh/keys/` | `%APPDATA%\dev.bastion.ssh\keys\` | `~/Library/Application Support/dev.bastion.ssh/keys/` |
| Server fingerprints | `~/.local/share/dev.bastion.ssh/known_hosts` | `%APPDATA%\dev.bastion.ssh\known_hosts` | `~/Library/Application Support/dev.bastion.ssh/known_hosts` |
| Master key, passphrases and passwords | Secret Service (GNOME Keyring / KWallet) | Credential Manager | macOS Keychain |

After importing a .pem you can delete the original: Bastión keeps its own encrypted copy.

## Project layout

```
src/                     UI (TypeScript)
  main.ts                Main window: tabs, sidebar, split view, shortcuts
  session.ts             One tab = one xterm.js terminal connected to an SSH session
  dialogs.ts             New connection, typography, passwords and fingerprints
  api.ts                 Types and calls into the Rust core
  styles.css             Styles (the design's dark theme)
src-tauri/src/           Core (Rust)
  lib.rs                 Commands the UI calls
  ssh.rs                 Connection, authentication, jump host, PTY and fingerprint checks (russh)
  vault.rs               Encrypted key vault + system keyring
  store.rs               Servers, groups and settings in local JSON
  fonts.rs               List of installed fonts (fontdb)
```

## Testing

```bash
npm run lint              # TypeScript + cargo fmt + clippy (no warnings)
npm test                  # Rust unit tests
```

The **integration tests** connect to a real SSH server and use the system
keyring. Two scripts set them up (Linux only):

```bash
sudo scripts/test-sshd.sh      # creates the `tester` user, the keys and an sshd on 127.0.0.1:2222
scripts/test-integration.sh    # runs the tests (with a temporary keyring if needed)
```

`test-sshd.sh` creates a system user with a password: only use it in CI or in a
disposable virtual machine or container. GitHub CI does this on every push.

They cover: ed25519 key, AWS RSA .pem, key with a passphrase, correct and wrong
password, jump host, terminal resize, remembered fingerprint, rejected
fingerprint, changed fingerprint and the encrypted vault.

## Continuous integration and releases

- **`.github/workflows/ci.yml`** — on every push to `main` and every pull request:
  builds the UI, runs format and clippy checks, builds the core on **Windows, macOS and Linux**
  and runs the integration tests against a real sshd.
- **`.github/workflows/release.yml`** — on **every merge into `main`**, publishes a
  GitHub release with the Windows (`.msi`, `.exe`), macOS (universal `.dmg`: Apple
  Silicon and Intel) and Linux (`.deb`, `.AppImage`, `.rpm`) installers. The release
  is only published once all three systems have built; if one fails it stays as a
  draft. Release notes are generated from the merged pull requests.

**Cutting a new version:** each release takes its version from `package.json`,
`src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` and is tagged `v<version>`, so
every merge into `main` needs a new version. In the pull request into `main`, bump
the number in those three files (they must match). The CI job *Release version*
fails if they differ or if that version was already released, so this is caught
before merging.

**Unsigned macOS builds:** without an Apple Developer account the app is only
*ad-hoc* signed, and on first launch macOS warns that it cannot verify the developer
(open it with right-click › Open, or from System Settings › Privacy & Security).
To sign and notarize it, add `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`,
`APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD` and `APPLE_TEAM_ID` as
repository secrets and pass them as `env` to the `tauri-action` step in `release.yml`.

In the repository's **Settings › Actions › General**, keep
*Read and write permissions* enabled so the workflow can create the release.

## Suggested next steps

- Drag a tab out into a new window (Tauri supports multiple windows).
- SFTP panel to upload and download files (`russh-sftp`).
- Port forwarding (`-L` / `-R` tunnels).
- Import servers from `~/.ssh/config`.
- Two-step authentication (keyboard-interactive) and host certificates.
- Terminal ligatures (`@xterm/addon-ligatures`) and per-group typography.
- Export and import the configuration to move it to another machine.

## License

[MIT](LICENSE) © 2026 Csierra036. You may use, copy, modify and distribute
Bastión, including for commercial purposes, as long as the copyright and license
notice are kept.
