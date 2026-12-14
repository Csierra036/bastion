# Bastión — gestor de conexiones SSH

A desktop app for **Windows, macOS and Linux** that organizes your SSH connections
into groups and opens them in tabs, like a browser. It runs **100% locally**:
no server, no API, no account. The only network traffic is the SSH connections
you open yourself.

Hecha con **Tauri 2**: núcleo en **Rust** y la interfaz en **TypeScript + HTML/CSS**,
con **xterm.js** como terminal.

![Bastión con dos sesiones en vista dividida](docs/captura.png)

## Qué hace ya

- Servidores agrupados (Producción, Staging, Cliente…), con buscador por nombre, IP, usuario o etiqueta.
- Autenticación con **archivo .pem** (RSA de AWS, ed25519, ECDSA; con o sin frase de paso), **contraseña** o **agente SSH** (ssh-agent en Linux, agente OpenSSH en Windows).
- **Host de salto** (jump host / bastión), igual que `ssh -J`.
- Varias sesiones a la vez en **pestañas**: reordenar arrastrando, cerrar con la rueda del ratón, **vista dividida** con dos sesiones.
- **Almacén cifrado de claves**: el .pem se guarda cifrado (XChaCha20-Poly1305) y la llave maestra vive en el llavero del sistema. El contenido de la clave nunca llega a la interfaz.
- **Verificación de huella** del servidor: la primera vez se pregunta; si la huella cambia después, se bloquea la conexión.
- **Tipografía configurable**: lista con scroll y buscador de todas las fuentes instaladas, filtro de monoespaciadas, tamaño, interlineado y grosor. Por defecto: **Inter** (interfaz) y **JetBrains Mono** (terminal), incluidas en la app.

## Requisitos para desarrollar

Comunes: [Rust](https://rustup.rs) (estable) y [Node.js](https://nodejs.org) 20 o superior.

**Windows 10/11**
- *Microsoft C++ Build Tools* (carga de trabajo "Desarrollo para el escritorio con C++").
- WebView2 ya viene instalado en Windows 10 (actualizado) y 11.

**macOS 10.15 or later**
- Xcode command line tools: `xcode-select --install`.
- The macOS Keychain and WebKit already ship with the system.

**Linux** (Debian, Ubuntu, Fedora, Arch, openSUSE y derivadas)
```bash
sudo scripts/install-linux-deps.sh            # añade --tests para las pruebas de integración
```
El script detecta la distribución e instala WebKitGTK 4.1, GTK 3, librsvg,
appindicator, OpenSSL y dbus con su gestor de paquetes (apt, dnf, pacman o zypper).
El CI compila y ejecuta todas las pruebas en Ubuntu, Debian, Fedora, Arch y openSUSE.
Para el almacén de claves hace falta un llavero del sistema desbloqueado
(GNOME Keyring o KWallet). En Ubuntu de escritorio ya viene así.

## Uso

```bash
npm install
npm run tauri dev      # abre la app en modo desarrollo (recarga al guardar)
npm run tauri build    # genera los instaladores
```

Los instaladores se crean en `src-tauri/target/release/bundle/`:
- Windows: `.msi` y `.exe` (NSIS)
- macOS: `.app` and `.dmg`
- Linux: `.deb`, `.AppImage` y `.rpm`

Cada sistema se compila en ese mismo sistema (el `.msi` en Windows, el `.deb` en Linux).
Para generar ambos automáticamente puedes usar GitHub Actions con `tauri-apps/tauri-action`.

## Atajos

Los atajos llevan **Shift** para no chocar con los del terminal (en bash, Ctrl+W borra una palabra y Ctrl+K borra hasta el final de la línea).
On **macOS**, **⌘** replaces Ctrl (⌘⇧T, ⌘⇧W…), ⌘1…⌘9 replaces Alt+1…9 and
⌘+click replaces Ctrl+click. Ctrl+Tab stays the same. ⌘C and ⌘V also copy and paste in the terminal.

| Atajo | Acción |
|---|---|
| Ctrl+Shift+T | Pestaña nueva |
| Ctrl+Shift+W | Cerrar pestaña |
| Ctrl+Tab / Ctrl+Shift+Tab | Siguiente / anterior pestaña |
| Alt+1 … Alt+9 | Ir a la pestaña N |
| Ctrl+Shift+D | Vista dividida |
| Ctrl+Shift+K | Buscar servidor |
| Ctrl+Shift+N | Nueva conexión |
| Ctrl+Shift+C / Ctrl+Shift+V | Copiar / pegar en el terminal |
| Ctrl+clic en un servidor | Abrir otra sesión al mismo servidor |
| R (sesión cerrada) | Reconectar |

## Dónde se guardan los datos

| What | Linux | Windows | macOS |
|---|---|---|---|
| Servers, groups and settings | `~/.config/dev.bastion.ssh/bastion.json` | `%APPDATA%\dev.bastion.ssh\bastion.json` | `~/Library/Application Support/dev.bastion.ssh/bastion.json` |
| .pem keys (encrypted) | `~/.local/share/dev.bastion.ssh/keys/` | `%APPDATA%\dev.bastion.ssh\keys\` | `~/Library/Application Support/dev.bastion.ssh/keys/` |
| Server fingerprints | `~/.local/share/dev.bastion.ssh/known_hosts` | `%APPDATA%\dev.bastion.ssh\known_hosts` | `~/Library/Application Support/dev.bastion.ssh/known_hosts` |
| Master key, passphrases and passwords | Secret Service (GNOME Keyring / KWallet) | Credential Manager | macOS Keychain |

Después de importar un .pem puedes borrar el original: Bastión conserva su propia copia cifrada.

## Estructura

```
src/                     Interfaz (TypeScript)
  main.ts                Ventana principal: pestañas, barra lateral, vista dividida, atajos
  session.ts             Una pestaña = un terminal xterm.js conectado a una sesión SSH
  dialogs.ts             Nueva conexión, tipografía, contraseñas y huellas
  api.ts                 Tipos y llamadas al núcleo en Rust
  styles.css             Estilos (tema oscuro del diseño)
src-tauri/src/           Núcleo (Rust)
  lib.rs                 Comandos que llama la interfaz
  ssh.rs                 Conexión, autenticación, salto, PTY y verificación de huella (russh)
  vault.rs               Almacén cifrado de claves + llavero del sistema
  store.rs               Servidores, grupos y ajustes en JSON local
  fonts.rs               Lista de fuentes instaladas (fontdb)
```

## Pruebas

```bash
npm run lint              # TypeScript + cargo fmt + clippy (sin avisos)
npm test                  # pruebas unitarias de Rust
```

Las **pruebas de integración** se conectan a un servidor SSH real y usan el llavero
del sistema. Hay dos scripts para prepararlas (solo Linux):

```bash
sudo scripts/test-sshd.sh      # crea el usuario `tester`, las claves y un sshd en 127.0.0.1:2222
scripts/test-integration.sh    # ejecuta las pruebas (con un llavero temporal si hace falta)
```

`test-sshd.sh` crea un usuario del sistema con contraseña: úsalo solo en CI o en una
máquina virtual o contenedor desechable. El CI de GitHub lo hace en cada push.

Cubren: clave ed25519, .pem RSA de AWS, clave con frase de paso, contraseña
correcta e incorrecta, host de salto, cambio de tamaño del terminal, huella
recordada, huella rechazada, huella cambiada y el almacén cifrado.

## Integración continua y versiones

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

## Siguientes pasos sugeridos

- Sacar una pestaña a una ventana nueva arrastrándola (Tauri admite varias ventanas).
- Panel SFTP para subir y bajar archivos (`russh-sftp`).
- Redirección de puertos (túneles `-L` / `-R`).
- Importar servidores desde `~/.ssh/config`.
- Autenticación de dos pasos (keyboard-interactive) y certificados de host.
- Ligaduras en el terminal (`@xterm/addon-ligatures`) y tipografía distinta por grupo.
- Exportar e importar la configuración para pasarla a otro equipo.

## Licencia

Aún sin licencia. Elige una (por ejemplo MIT, Apache-2.0 o GPL-3.0) y añade el archivo
`LICENSE` antes de publicar el repositorio si quieres que otros puedan usar el código.
