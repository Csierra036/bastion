import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/inter/700.css";
import "@fontsource/jetbrains-mono/400.css";
import "@fontsource/jetbrains-mono/500.css";
import "@fontsource/jetbrains-mono/700.css";
import "@xterm/xterm/css/xterm.css";
import "./styles.css";

import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, fontStack, type Data, type Group, type Server, type Settings } from "./api";
import { alertError, confirmDialog, serverDialog, settingsDialog } from "./dialogs";
import { h, icon } from "./dom";
import { isMac, modKey, shortcut } from "./platform";
import { Session } from "./session";

const state = {
  data: null as unknown as Data,
  sessions: [] as Session[],
  active: null as string | null,
  split: false,
  query: "",
  collapsed: new Set<string>(),
  recent: [] as string[], // ids de servidores, el más reciente primero
};

const $ = (id: string) => document.getElementById(id)!;
const win = getCurrentWindow();

// ---------- Utilidades ----------

const groupOf = (s: Server): Group | undefined => state.data.groups.find((g) => g.id === s.groupId);
const colorOf = (s: Server) => groupOf(s)?.color ?? "#9AA3B2";
const active = () => state.sessions.find((s) => s.tabId === state.active) ?? null;

function setData(d: Data) {
  state.data = d;
  applyUiSettings(d.settings);
  renderAll();
}

function applyUiSettings(s: Settings) {
  const root = document.documentElement.style;
  root.setProperty("--ui-font", fontStack(s.uiFont, false));
  root.setProperty("--ui-size", `${s.uiSize}px`);
  for (const sess of state.sessions) sess.applySettings(s);
}

function matches(s: Server, q: string) {
  if (!q) return true;
  const hay = [s.name, s.host, s.user, groupOf(s)?.name ?? "", ...s.tags].join(" ").toLowerCase();
  return q.toLowerCase().split(/\s+/).every((w) => hay.includes(w));
}

// ---------- Acciones ----------

async function openServer(server: Server, forceNew = false) {
  const existing = state.sessions.find((s) => s.server.id === server.id);
  if (existing && !forceNew) return activate(existing.tabId);

  const sess = new Session(server, state.data.settings, () => renderChrome());
  sess.onFocus = () => { if (state.active !== sess.tabId) activate(sess.tabId, false); };
  state.sessions.push(sess);
  state.recent = [server.id, ...state.recent.filter((id) => id !== server.id)].slice(0, 8);
  activate(sess.tabId);
  await document.fonts.load(`${state.data.settings.monoSize}px ${fontStack(state.data.settings.monoFont, true)}`).catch(() => {});
  sess.fitNow();
  sess.connect();
}

function activate(tabId: string | null, focus = true) {
  state.active = tabId;
  renderAll();
  if (focus) active()?.focus();
}

async function closeTab(tabId: string) {
  const i = state.sessions.findIndex((s) => s.tabId === tabId);
  if (i < 0) return;
  const sess = state.sessions[i];
  if (sess.state === "connected" &&
      !(await confirmDialog("Cerrar sesión", `¿Cerrar la sesión abierta en ${sess.server.name}?`, null, "Cerrar"))) return;
  sess.dispose();
  state.sessions.splice(i, 1);
  if (state.active === tabId) {
    const next = state.sessions[i] ?? state.sessions[i - 1] ?? null;
    activate(next?.tabId ?? null);
  } else {
    renderAll();
  }
}

function cycleTabs(dir: 1 | -1) {
  if (!state.sessions.length) return;
  const i = state.sessions.findIndex((s) => s.tabId === state.active);
  const next = state.sessions[(i + dir + state.sessions.length) % state.sessions.length];
  activate(next.tabId);
}

async function newConnection(editing: Server | null = null) {
  const d = await serverDialog(state.data, editing);
  if (!d) return;
  // Si se borró un servidor con pestañas abiertas, se cierran.
  for (const s of [...state.sessions]) {
    const updated = d.servers.find((x) => x.id === s.server.id);
    if (!updated) { s.dispose(); state.sessions = state.sessions.filter((x) => x !== s); }
    else s.server = updated;
  }
  if (state.active && !state.sessions.some((s) => s.tabId === state.active)) state.active = state.sessions[0]?.tabId ?? null;
  setData(d);
}

async function openSettings() {
  const d = await settingsDialog(state.data, (s) => applyUiSettings(s));
  if (d) setData(d);
}

// ---------- Pintado ----------

function renderAll() {
  renderSidebar();
  renderPanes();
  renderChrome();
}

/** Pestañas, barra de dirección y barra de estado (cambian con el estado de conexión). */
function renderChrome() {
  renderTabs();
  renderAddress();
  renderStatus();
  renderSidebarDots();
}

let dragTab: string | null = null;

function renderTabs() {
  const el = $("tabs");
  el.replaceChildren(...state.sessions.map((s) => {
    const on = s.tabId === state.active;
    const tab = h("div", {
      class: on ? "tab on" : "tab", role: "tab", "aria-selected": String(on), draggable: "true",
      title: `${s.server.user}@${s.server.host}`,
    },
      h("button", { class: "tab-main", onclick: () => activate(s.tabId) },
        h("span", { class: "dot", style: `background:${colorOf(s.server)}` }),
        h("span", { class: "tab-name" }, s.server.name),
        s.state === "connecting" ? h("span", { class: "spinner", "aria-label": "Conectando" }) : null,
        s.state === "closed" || s.state === "error" ? h("span", { class: "tab-off" }, "desconectada") : null),
      h("button", { class: "tab-close", "aria-label": `Cerrar ${s.server.name}`, onclick: () => closeTab(s.tabId) }, icon("close", 12)),
    );
    // Clic con la rueda cierra; arrastrar reordena.
    tab.addEventListener("auxclick", (e) => { if (e.button === 1) closeTab(s.tabId); });
    tab.addEventListener("dragstart", (e) => { dragTab = s.tabId; e.dataTransfer?.setData("text/plain", s.tabId); tab.classList.add("dragging"); });
    tab.addEventListener("dragend", () => { dragTab = null; renderTabs(); });
    tab.addEventListener("dragover", (e) => { if (dragTab && dragTab !== s.tabId) { e.preventDefault(); tab.classList.add("drop"); } });
    tab.addEventListener("dragleave", () => tab.classList.remove("drop"));
    tab.addEventListener("drop", (e) => {
      e.preventDefault();
      const from = state.sessions.findIndex((x) => x.tabId === dragTab);
      const to = state.sessions.findIndex((x) => x.tabId === s.tabId);
      if (from < 0 || to < 0) return;
      const [moved] = state.sessions.splice(from, 1);
      state.sessions.splice(to, 0, moved);
      renderAll();
    });
    return tab;
  }));
}

function renderAddress() {
  const s = active();
  const el = $("address");
  if (!s) {
    el.replaceChildren(h("span", { class: "muted" }, "Pestaña nueva — elige un servidor"));
  } else {
    const jump = s.server.jumpId ? state.data.servers.find((x) => x.id === s.server.jumpId) : null;
    const key = s.server.auth.kind === "key" ? state.data.keys.find((k) => s.server.auth.kind === "key" && k.id === s.server.auth.keyId) : null;
    const authLabel = key ? `Clave · ${key.name}` : s.server.auth.kind === "password" ? "Contraseña" : s.server.auth.kind === "agent" ? "Agente SSH" : "Clave";
    el.replaceChildren(
      h("span", { class: `lock ${s.state}` }, icon("lock")),
      h("span", { class: "cmd" }, `ssh ${s.server.user}@${s.server.host}${s.server.port !== 22 ? ` -p ${s.server.port}` : ""}${jump ? ` -J ${jump.name}` : ""}`),
      h("span", { class: "chips" },
        h("span", { class: "chip" }, authLabel),
        h("span", { class: "chip", style: `color:${colorOf(s.server)}` }, groupOf(s.server)?.name ?? "")),
    );
  }
  const has = !!s;
  ($("btn-reconnect") as HTMLButtonElement).disabled = !has;
  ($("btn-disconnect") as HTMLButtonElement).disabled = !has || s?.state !== "connected";
  const split = $("btn-split") as HTMLButtonElement;
  split.disabled = state.sessions.length < 2;
  split.setAttribute("aria-pressed", String(state.split && state.sessions.length > 1));
}

function renderStatus() {
  const n = state.sessions.filter((s) => s.state === "connected").length;
  const s = active();
  $("statusbar").replaceChildren(
    h("span", { class: n ? "ok" : "" }, `● ${n} ${n === 1 ? "sesión conectada" : "sesiones conectadas"}`),
    h("span", {}, s ? `${s.server.name} · ${s.size}` : ""),
    h("span", { class: "grow" }),
    h("span", {}, `${shortcut("Shift", "T")} new tab · ${isMac ? "⌃⇥" : "Ctrl+Tab"} switch · ${shortcut("Shift", "W")} close · ${shortcut("Shift", "C")}/V copy and paste`),
  );
}

function renderSidebar() {
  const q = state.query.trim();
  const groups = $("groups");
  const nodes: Node[] = [];
  for (const g of state.data.groups) {
    const servers = state.data.servers.filter((s) => s.groupId === g.id && matches(s, q));
    if (q && !servers.length) continue;
    const open = q ? true : !state.collapsed.has(g.id);
    nodes.push(h("div", { class: "group" },
      h("button", { class: "group-head", "aria-expanded": String(open), onclick: () => {
        state.collapsed.has(g.id) ? state.collapsed.delete(g.id) : state.collapsed.add(g.id);
        renderSidebar();
      } },
        h("span", { class: open ? "chev open" : "chev" }, icon("chevron", 12)),
        h("span", { class: "swatch-sm", style: `background:${g.color}` }),
        h("span", { class: "grow" }, g.name),
        h("span", { class: "count" }, String(servers.length))),
      open ? h("div", { class: "group-items" }, servers.map((s) =>
        h("div", { class: active()?.server.id === s.id ? "srv on" : "srv" },
          h("button", { class: "srv-main", "data-server": s.id, title: `Click: open · ${isMac ? "⌘+click" : "Ctrl+click"}: open another session`,
            onclick: (e: Event) => openServer(s, modKey(e as MouseEvent)) },
            h("span", { class: "dot status" }),
            h("span", { class: "srv-text" },
              h("span", { class: "srv-name" }, s.name),
              h("span", { class: "srv-sub" }, `${s.user}@${s.host}${s.jumpId ? " · salto" : ""}`))),
          h("button", { class: "icon-btn srv-edit", "aria-label": `Editar ${s.name}`, onclick: () => newConnection(s) }, icon("edit", 13)),
        ))) : null,
    ));
  }
  if (!state.data.servers.length) {
    nodes.push(h("p", { class: "muted pad" }, "Aún no tienes servidores. Pulsa «Nueva conexión» para añadir el primero."));
  } else if (q && !nodes.length) {
    nodes.push(h("p", { class: "muted pad" }, "Ningún servidor coincide con la búsqueda."));
  }
  groups.replaceChildren(...nodes);
  const k = state.data.keys.length;
  $("vault-info").replaceChildren(icon("key", 15), h("span", {}, `Almacén de claves · ${k} ${k === 1 ? "archivo .pem cifrado" : "archivos .pem cifrados"}`));
  renderSidebarDots();
}

/** Punto de estado junto a cada servidor: verde conectado, ámbar conectando. */
function renderSidebarDots() {
  document.querySelectorAll<HTMLElement>(".srv-main").forEach((b) => {
    const sess = state.sessions.filter((s) => s.server.id === b.dataset.server);
    const dot = b.querySelector(".status") as HTMLElement;
    const st = sess.some((s) => s.state === "connected") ? "connected" : sess.some((s) => s.state === "connecting") ? "connecting" : "idle";
    dot.dataset.state = st;
    dot.setAttribute("aria-label", st === "connected" ? "Conectado" : st === "connecting" ? "Conectando" : "Sin sesión");
  });
}

function homeView(): HTMLElement {
  const recent = state.recent.map((id) => state.data.servers.find((s) => s.id === id)).filter(Boolean) as Server[];
  const cards = (recent.length ? recent : state.data.servers.slice(0, 8)).map((s) =>
    h("button", { class: "card", onclick: () => openServer(s) },
      h("span", { class: "card-group", style: `color:${colorOf(s)}` }, h("span", { class: "dot", style: `background:${colorOf(s)}` }), groupOf(s)?.name ?? ""),
      h("span", { class: "card-name" }, s.name),
      h("span", { class: "card-sub" }, `${s.user}@${s.host}`)));
  return h("div", { class: "home" },
    h("h1", {}, state.data.servers.length ? "¿A dónde te conectas?" : "Bienvenido a Bastión"),
    state.data.servers.length
      ? h("section", { class: "stack" }, h("h2", { class: "label" }, recent.length ? "Recientes" : "Servidores"), h("div", { class: "cards" }, cards))
      : h("p", { class: "muted" }, "Guarda tu primer servidor con su archivo .pem y ábrelo en una pestaña."),
    h("button", { class: "btn primary", onclick: () => newConnection() }, "Nueva conexión"),
  );
}

function renderPanes() {
  const panes = $("panes");
  const s = active();
  if (!s) {
    for (const x of state.sessions) x.el.classList.add("off");
    panes.querySelector(".home")?.remove();
    panes.className = "panes";
    panes.append(homeView());
    return;
  }
  panes.querySelector(".home")?.remove();
  // En vista dividida se muestra la pestaña activa junto a la anterior usada.
  const other = state.split ? state.sessions.find((x) => x !== s) ?? null : null;
  panes.className = other ? "panes split" : "panes";
  for (const x of state.sessions) {
    // Las pestañas ocultas siguen en la página (invisibles) para no perder su lienzo.
    const visible = x === s || x === other;
    x.mount(panes);
    x.el.classList.toggle("off", !visible);
    x.el.classList.toggle("focused", x === s);
    x.el.style.order = x === s ? "0" : "1";
  }
  requestAnimationFrame(() => { s.fitNow(); other?.fitNow(); });
}

// ---------- Eventos ----------

function bind() {
  $("search").addEventListener("input", (e) => { state.query = (e.target as HTMLInputElement).value; renderSidebar(); });
  $("search").addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      const first = state.data.servers.find((s) => matches(s, state.query.trim()));
      if (first) openServer(first);
    }
  });
  $("btn-new").addEventListener("click", () => newConnection());
  $("btn-home").addEventListener("click", () => activate(null));
  $("btn-settings").addEventListener("click", openSettings);
  $("btn-split").addEventListener("click", () => { state.split = !state.split; renderAll(); });
  $("btn-reconnect").addEventListener("click", () => active()?.reconnect());
  $("btn-disconnect").addEventListener("click", () => active()?.disconnect());
  $("win-min").addEventListener("click", () => win.minimize());
  $("win-max").addEventListener("click", () => win.toggleMaximize());
  $("win-close").addEventListener("click", () => win.close());
  // Every way of closing the window lands here: our own button, the macOS
  // traffic light and the system shortcut (Alt+F4, Cmd+W).
  win.onCloseRequested(async (e) => {
    const open = state.sessions.filter((s) => s.state === "connected").length;
    if (open && !(await confirmDialog("Quit Bastión", `There ${open === 1 ? "is 1 open session" : `are ${open} open sessions`}. Close everything?`, null, "Quit"))) {
      e.preventDefault();
      return;
    }
    state.sessions.forEach((s) => s.disconnect());
  });
  const newTab = `New tab (${shortcut("Shift", "T")})`;
  $("btn-home").title = newTab;
  $("btn-home").setAttribute("aria-label", newTab);
  $("btn-split").title = `Show two sessions at once (${shortcut("Shift", "D")})`;
  $("search-kbd").textContent = shortcut("Shift", "K");

  // Atajos con Shift para no chocar con los del terminal (Ctrl+W, Ctrl+T, Ctrl+K en bash).
  document.addEventListener("keydown", (e) => {
    if (document.querySelector(".backdrop")) return;
    const k = e.key.toLowerCase();
    let handled = true;
    // macOS: Cmd takes Ctrl's place. Cmd+C / Cmd+V also work without Shift
    // through the native Edit menu.
    const mod = modKey(e);
    if (e.ctrlKey && e.key === "Tab") cycleTabs(e.shiftKey ? -1 : 1);
    else if (mod && e.shiftKey && k === "t") activate(null);
    else if (mod && e.shiftKey && k === "w") { if (state.active) closeTab(state.active); }
    else if (mod && e.shiftKey && k === "k") ($("search") as HTMLInputElement).focus();
    else if (mod && e.shiftKey && k === "d") { state.split = !state.split; renderAll(); }
    else if (mod && e.shiftKey && k === "n") newConnection();
    else if (mod && e.shiftKey && k === "c") { const t = active()?.term.getSelection(); if (t) navigator.clipboard.writeText(t); }
    else if (mod && e.shiftKey && k === "v") { navigator.clipboard.readText().then((t) => active()?.term.paste(t)).catch(() => {}); }
    // Tab N: Alt+N elsewhere, Cmd+N on macOS (Option+digit types symbols there).
    else if ((isMac ? e.metaKey && !e.shiftKey : e.altKey && !e.ctrlKey) && /^[1-9]$/.test(e.key)) {
      const s = state.sessions[Number(e.key) - 1]; if (s) activate(s.tabId);
    }
    else handled = false;
    if (handled) { e.preventDefault(); e.stopPropagation(); }
  }, true);
}

async function main() {
  document.documentElement.classList.toggle("mac", isMac);
  bind();
  try {
    setData(await api.load());
  } catch (e) {
    alertError(`No se pudieron cargar los datos: ${e}`);
  }
}

main();
