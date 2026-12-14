// Una pestaña = una sesión SSH con su propio terminal xterm.js.
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { WebglAddon } from "@xterm/addon-webgl";
import { api, Channel, fontStack, type Server, type Settings, type SshEvent } from "./api";
import { confirmDialog, promptSecret } from "./dialogs";

export type SessionState = "connecting" | "connected" | "closed" | "error";

const THEME = {
  background: "#0B0D10", foreground: "#D7DCE4", cursor: "#5EEAD4", cursorAccent: "#0B0D10",
  selectionBackground: "#2B4F4A",
  black: "#1B1F27", red: "#F87171", green: "#7EE2A8", yellow: "#FCD34D", blue: "#60A5FA",
  magenta: "#C084FC", cyan: "#67E8F9", white: "#D7DCE4",
  brightBlack: "#5B6472", brightRed: "#FCA5A5", brightGreen: "#A7F3D0", brightYellow: "#FDE68A",
  brightBlue: "#93C5FD", brightMagenta: "#D8B4FE", brightCyan: "#A5F3FC", brightWhite: "#F3F5F8",
};

let counter = 0;

export class Session {
  readonly tabId = `tab-${++counter}`;
  /** Contenedor de la pestaña: título (visible en vista dividida) + terminal. */
  readonly el: HTMLDivElement;
  private host: HTMLDivElement;
  readonly term: Terminal;
  private fit = new FitAddon();
  private webgl: WebglAddon | null = null;
  private sshId: string | null = null;
  /** Se resuelve con el id de la sesión en Rust (los avisos pueden llegar antes). */
  private pendingId: Promise<string | null> = Promise.resolve(null);
  private resizeObs: ResizeObserver;
  state: SessionState = "connecting";
  /** Lo asigna la ventana principal: activar esta pestaña al hacer clic en su panel. */
  onFocus?: () => void;
  /** Para el atajo "R" cuando la sesión está cerrada. */
  private closedHint = false;

  constructor(public server: Server, settings: Settings, private onChange: () => void) {
    this.el = document.createElement("div");
    this.el.className = "pane";
    const title = document.createElement("div");
    title.className = "pane-title";
    title.textContent = server.name;
    this.host = document.createElement("div");
    this.host.className = "term-host";
    this.el.append(title, this.host);
    this.el.addEventListener("mousedown", () => this.onFocus?.());
    this.term = new Terminal({
      theme: THEME,
      allowProposedApi: true,
      cursorBlink: true,
      scrollback: 10000,
      ...this.fontOptions(settings),
    });
    this.term.loadAddon(this.fit);
    this.term.onData((d) => {
      if (this.state === "connected" && this.sshId) {
        api.sshWrite(this.sshId, d).catch(() => {});
      } else if (this.closedHint && (d === "r" || d === "R")) {
        this.reconnect();
      }
    });
    this.term.onResize(({ cols, rows }) => {
      if (this.sshId && this.state === "connected") api.sshResize(this.sshId, cols, rows).catch(() => {});
    });
    this.resizeObs = new ResizeObserver(() => this.fitNow());
  }

  /** Coloca el terminal en la página (solo la primera vez). */
  mount(parent: HTMLElement) {
    if (this.el.parentElement !== parent) parent.append(this.el);
    if (!this.term.element) {
      this.term.open(this.host);
      try {
        const webgl = new WebglAddon();
        webgl.onContextLoss(() => { webgl.dispose(); this.webgl = null; });
        this.term.loadAddon(webgl);
        this.webgl = webgl;
      } catch {
        /* sin WebGL: xterm usa su renderizador normal */
      }
      this.resizeObs.observe(this.host);
    }
    this.fitNow();
  }

  fitNow() {
    if (this.host.offsetWidth > 0 && this.host.offsetHeight > 0) {
      try { this.fit.fit(); } catch { /* aún sin medidas */ }
      // Al volver a mostrarse (cambio de pestaña o vista dividida) hay que repintar.
      this.webgl?.clearTextureAtlas();
      this.term.refresh(0, this.term.rows - 1);
    }
  }

  focus() { this.term.focus(); }

  get size() { return `${this.term.cols}×${this.term.rows}`; }

  private fontOptions(s: Settings) {
    return {
      fontFamily: fontStack(s.monoFont, true),
      fontSize: s.monoSize,
      lineHeight: s.lineHeight,
      fontWeight: s.fontWeight as 400,
      fontWeightBold: Math.min(s.fontWeight + 300, 900) as 700,
    };
  }

  applySettings(s: Settings) {
    Object.assign(this.term.options, this.fontOptions(s));
    this.fitNow();
  }

  private note(text: string, color = "90") {
    this.term.write(`\r\n\x1b[${color}m${text}\x1b[0m\r\n`);
  }

  private setState(s: SessionState) {
    this.state = s;
    this.onChange();
  }

  async connect(secrets: { passphrase?: string; password?: string } = {}): Promise<void> {
    this.closedHint = false;
    this.setState("connecting");
    const onData = new Channel<ArrayBuffer | number[]>();
    onData.onmessage = (chunk) => {
      this.term.write(chunk instanceof ArrayBuffer ? new Uint8Array(chunk) : Uint8Array.from(chunk));
    };
    const onEvent = new Channel<SshEvent>();
    onEvent.onmessage = (e) => this.handleEvent(e);

    const call = api.sshConnect(this.server.id, this.term.cols, this.term.rows, secrets, onData, onEvent);
    this.pendingId = call.catch(() => null);
    try {
      this.sshId = await call;
    } catch (err) {
      const msg = String(err);
      if (msg.includes("PASSPHRASE_REQUIRED")) {
        const p = await promptSecret("Frase de paso", `La clave de ${this.server.name} está protegida. Escribe su frase de paso.`);
        if (p !== null) return this.connect({ ...secrets, passphrase: p });
      } else if (msg.includes("PASSWORD_REQUIRED")) {
        const p = await promptSecret("Contraseña", `Contraseña de ${this.server.user}@${this.server.host}`);
        if (p !== null) return this.connect({ ...secrets, password: p });
      } else {
        this.note(msg, "31");
      }
      this.markClosed();
      this.setState("error");
    }
  }

  private async handleEvent(e: SshEvent) {
    switch (e.type) {
      case "status":
        this.note(e.message);
        break;
      case "hostKeyUnknown": {
        const ok = await confirmDialog(
          "Servidor desconocido",
          `Es la primera vez que te conectas a ${e.host}. Comprueba que su huella coincide con la del servidor antes de continuar.`,
          e.fingerprint,
          "Confiar y conectar",
        );
        const id = this.sshId ?? (await this.pendingId);
        if (id) await api.sshTrustHost(id, ok);
        if (!ok) this.note("Conexión cancelada: huella no aceptada.", "33");
        break;
      }
      case "connected":
        this.term.write("\r\n");
        this.setState("connected");
        this.term.focus();
        break;
      case "closed":
        this.note(e.reason ?? "Sesión cerrada.", "90");
        this.markClosed();
        this.setState("closed");
        break;
      case "error":
        this.note(e.message, "31");
        this.markClosed();
        this.setState("error");
        break;
    }
  }

  private markClosed() {
    this.sshId = null;
    this.closedHint = true;
    this.term.write("\x1b[90mPulsa R para reconectar.\x1b[0m\r\n");
  }

  reconnect() {
    if (this.sshId) api.sshClose(this.sshId).catch(() => {});
    this.sshId = null;
    this.term.write("\r\n");
    this.connect();
  }

  disconnect() {
    if (this.sshId) api.sshClose(this.sshId).catch(() => {});
  }

  dispose() {
    this.disconnect();
    this.resizeObs.disconnect();
    this.term.dispose();
    this.el.remove();
  }
}
