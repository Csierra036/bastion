// Puente con el núcleo en Rust. `invoke` es una llamada interna del programa:
// no usa red ni abre puertos.
import { Channel, invoke } from "@tauri-apps/api/core";

export type Auth = { kind: "key"; keyId: string } | { kind: "password" } | { kind: "agent" };

export interface Group { id: string; name: string; color: string }

export interface Server {
  id: string;
  name: string;
  groupId: string;
  host: string;
  port: number;
  user: string;
  auth: Auth;
  jumpId: string | null;
  tags: string[];
  keepaliveSecs: number | null;
}

export interface KeyMeta { id: string; name: string; algorithm: string; fingerprint: string; encrypted: boolean }

export interface Settings {
  uiFont: string;
  monoFont: string;
  uiSize: number;
  monoSize: number;
  lineHeight: number;
  fontWeight: number;
  ligatures: boolean;
}

export interface Data { groups: Group[]; servers: Server[]; keys: KeyMeta[]; settings: Settings }

export interface FontInfo { family: string; monospace: boolean }

export type SshEvent =
  | { type: "status"; message: string }
  | { type: "hostKeyUnknown"; host: string; fingerprint: string }
  | { type: "connected" }
  | { type: "closed"; reason: string | null }
  | { type: "error"; message: string };

export const api = {
  load: () => invoke<Data>("load_data"),
  saveGroup: (group: Group) => invoke<Data>("save_group", { group }),
  deleteGroup: (id: string) => invoke<Data>("delete_group", { id }),
  saveServer: (server: Server, password: string | null) => invoke<Data>("save_server", { server, password }),
  deleteServer: (id: string) => invoke<Data>("delete_server", { id }),
  importKey: (path: string, name: string, passphrase: string | null, rememberPassphrase: boolean) =>
    invoke<Data>("import_key", { path, name, passphrase, rememberPassphrase }),
  deleteKey: (id: string) => invoke<Data>("delete_key", { id }),
  saveSettings: (settings: Settings) => invoke<Data>("save_settings", { settings }),
  listFonts: () => invoke<FontInfo[]>("list_fonts"),

  sshConnect: (
    serverId: string,
    cols: number,
    rows: number,
    secrets: { passphrase?: string; password?: string },
    onData: Channel<ArrayBuffer | number[]>,
    onEvent: Channel<SshEvent>,
  ) =>
    invoke<string>("ssh_connect", {
      serverId, cols, rows,
      passphrase: secrets.passphrase ?? null,
      password: secrets.password ?? null,
      onData, onEvent,
    }),
  sshWrite: (sessionId: string, data: string) => invoke<void>("ssh_write", { sessionId, data }),
  sshResize: (sessionId: string, cols: number, rows: number) => invoke<void>("ssh_resize", { sessionId, cols, rows }),
  sshClose: (sessionId: string) => invoke<void>("ssh_close", { sessionId }),
  sshTrustHost: (sessionId: string, accept: boolean) => invoke<void>("ssh_trust_host", { sessionId, accept }),
};

/** Fuentes que vienen dentro de la app (no dependen del sistema). */
export const BUNDLED_FONTS: FontInfo[] = [
  { family: "Inter", monospace: false },
  { family: "JetBrains Mono", monospace: true },
];

export const DEFAULT_SETTINGS: Settings = {
  uiFont: "Inter", monoFont: "JetBrains Mono", uiSize: 13, monoSize: 13,
  lineHeight: 1.2, fontWeight: 400, ligatures: true,
};

export function fontStack(family: string, mono: boolean): string {
  const safe = family.replace(/["\\]/g, "");
  return mono
    ? `"${safe}", ui-monospace, "SF Mono", Menlo, Consolas, monospace`
    : `"${safe}", system-ui, -apple-system, "Segoe UI", sans-serif`;
}

export { Channel };
