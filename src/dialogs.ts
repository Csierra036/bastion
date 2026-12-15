// Modal dialogs: confirmations, passwords, new connection and typography.
import { open as openFile } from "@tauri-apps/plugin-dialog";
import { api, BUNDLED_FONTS, DEFAULT_SETTINGS, fontStack, type Auth, type Data, type FontInfo, type Server, type Settings } from "./api";
import { h, icon } from "./dom";

const root = () => document.getElementById("modal-root")!;

/** Opens a modal; returns a function that closes it. Esc closes it. */
function modal(title: string, body: Node, footer: Node, onCancel: () => void, wide = false) {
  const prevFocus = document.activeElement as HTMLElement | null;
  const close = () => {
    backdrop.remove();
    document.removeEventListener("keydown", onKey, true);
    prevFocus?.focus();
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") { e.stopPropagation(); close(); onCancel(); }
  };
  const box = h("div", { class: wide ? "modal wide" : "modal", role: "dialog", "aria-modal": "true", "aria-label": title },
    h("div", { class: "modal-head" },
      h("h2", {}, title),
      h("button", { class: "icon-btn", "aria-label": "Close", onclick: () => { close(); onCancel(); } }, icon("close")),
    ),
    h("div", { class: "modal-body" }, body),
    h("div", { class: "modal-foot" }, footer),
  );
  const backdrop = h("div", { class: "backdrop" }, box);
  root().append(backdrop);
  document.addEventListener("keydown", onKey, true);
  queueMicrotask(() => (box.querySelector("input, select, button.primary") as HTMLElement | null)?.focus());
  return close;
}

export function promptSecret(title: string, message: string): Promise<string | null> {
  return new Promise((resolve) => {
    const input = h("input", { type: "password", class: "input", autocomplete: "off" });
    const form = h("form", { class: "stack" }, h("p", { class: "muted" }, message), input);
    const ok = h("button", { class: "btn primary", type: "submit" }, "Continue");
    ok.setAttribute("form", "secret-form");
    form.id = "secret-form";
    const close = modal(title, form, h("div", { class: "row end" },
      h("button", { class: "btn", type: "button", onclick: () => { close(); resolve(null); } }, "Cancel"), ok), () => resolve(null));
    form.addEventListener("submit", (e) => { e.preventDefault(); close(); resolve(input.value); });
  });
}

export function confirmDialog(title: string, message: string, code: string | null, okText: string, danger = false): Promise<boolean> {
  return new Promise((resolve) => {
    const body = h("div", { class: "stack" }, h("p", {}, message), code ? h("code", { class: "fingerprint" }, code) : null);
    const close = modal(title, body, h("div", { class: "row end" },
      h("button", { class: "btn", onclick: () => { close(); resolve(false); } }, "Cancel"),
      h("button", { class: danger ? "btn danger-solid" : "btn primary", onclick: () => { close(); resolve(true); } }, okText),
    ), () => resolve(false));
  });
}

export function alertError(message: string) {
  const close = modal("Could not complete", h("p", {}, message),
    h("div", { class: "row end" }, h("button", { class: "btn primary", onclick: () => close() }, "OK")), () => {});
}

const GROUP_COLORS = ["#F59E0B", "#60A5FA", "#C084FC", "#34D399", "#F472B6", "#5EEAD4"];

function field(label: string, control: HTMLElement, cls = "") {
  return h("label", { class: `field ${cls}` }, h("span", {}, label), control);
}

/**
 * Create or edit a server. Returns the updated data, or null if cancelled.
 */
export function serverDialog(data: Data, editing: Server | null): Promise<Data | null> {
  return new Promise((resolve) => {
    let authKind: Auth["kind"] = editing?.auth.kind ?? "key";
    let pemPath: string | null = null;

    const name = h("input", { class: "input", value: editing?.name ?? "", placeholder: "api-prod-01" });
    const host = h("input", { class: "input mono", value: editing?.host ?? "", placeholder: "10.0.1.12 or server.example.com", required: true });
    const port = h("input", { class: "input mono", type: "number", min: 1, max: 65535, value: editing?.port ?? 22 });
    const user = h("input", { class: "input mono", value: editing?.user ?? "", placeholder: "ubuntu", required: true });

    // Existing group or a new one
    const group = h("select", { class: "input" },
      data.groups.map((g) => h("option", { value: g.id, selected: g.id === editing?.groupId }, g.name)),
      h("option", { value: "__new" }, "+ Create new group…"));
    const newGroupName = h("input", { class: "input", placeholder: "Group name" });
    let newGroupColor = GROUP_COLORS[data.groups.length % GROUP_COLORS.length];
    const swatches = h("div", { class: "swatches", role: "radiogroup", "aria-label": "Group color" });
    const drawSwatches = () => swatches.replaceChildren(...GROUP_COLORS.map((c) => h("button", {
      type: "button", class: "swatch", role: "radio", "aria-checked": String(c === newGroupColor), "aria-label": c,
      style: `background:${c}`, onclick: () => { newGroupColor = c; drawSwatches(); },
    })));
    drawSwatches();
    const newGroupRow = h("div", { class: "row", hidden: true }, newGroupName, swatches);
    group.addEventListener("change", () => { newGroupRow.hidden = group.value !== "__new"; });

    // Authentication
    const keySelect = h("select", { class: "input" },
      data.keys.map((k) => h("option", { value: k.id, selected: editing?.auth.kind === "key" && editing.auth.keyId === k.id }, `${k.name} · ${k.algorithm}`)),
      h("option", { value: "__import", selected: data.keys.length === 0 }, "Import a .pem file…"));
    const pemLabel = h("span", { class: "muted" }, "No file chosen");
    const pemName = h("input", { class: "input", placeholder: "Key name" });
    const passphrase = h("input", { class: "input", type: "password", placeholder: "Only if the key has one", autocomplete: "off" });
    const rememberPass = h("input", { type: "checkbox", checked: true });
    const pickPem = h("button", { type: "button", class: "btn" }, icon("folder"), "Choose .pem…");
    pickPem.addEventListener("click", async () => {
      const file = await openFile({ multiple: false, directory: false, title: "Choose private key",
        filters: [{ name: "Private key", extensions: ["pem", "key", "ppk", "*"] }] });
      if (typeof file === "string") {
        pemPath = file;
        const base = file.split(/[\\/]/).pop() ?? file;
        pemLabel.textContent = base;
        if (!pemName.value) pemName.value = base.replace(/\.(pem|key)$/i, "");
      }
    });
    const importBox = h("div", { class: "import-box stack" },
      h("div", { class: "row" }, pickPem, pemLabel),
      h("div", { class: "grid2" }, field("Key name", pemName), field("Passphrase", passphrase)),
      h("label", { class: "check" }, rememberPass, "Remember the passphrase in the system keyring"),
    );
    const syncImport = () => { importBox.hidden = keySelect.value !== "__import"; };
    keySelect.addEventListener("change", syncImport);
    syncImport();

    const password = h("input", { class: "input", type: "password", autocomplete: "off",
      placeholder: editing?.auth.kind === "password" ? "Leave empty to keep the saved one" : "" });
    const savePassword = h("input", { type: "checkbox", checked: true });

    const keyPanel = h("div", { class: "stack" }, field("Key", keySelect), importBox);
    const passPanel = h("div", { class: "stack" }, field("Password", password),
      h("label", { class: "check" }, savePassword, "Save it in the system keyring (otherwise it is asked for when connecting)"));
    const agentPanel = h("p", { class: "muted" }, "The keys loaded in ssh-agent (Linux) or the Windows OpenSSH agent will be used.");
    const segButtons: HTMLButtonElement[] = [];
    const seg = h("div", { class: "segmented", role: "group", "aria-label": "Authentication method" });
    const drawAuth = () => {
      keyPanel.hidden = authKind !== "key";
      passPanel.hidden = authKind !== "password";
      agentPanel.hidden = authKind !== "agent";
      segButtons.forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.kind === authKind)));
    };
    for (const [kind, label] of [["key", ".pem file"], ["password", "Password"], ["agent", "SSH agent"]] as const) {
      const b = h("button", { type: "button", "data-kind": kind, onclick: () => { authKind = kind; drawAuth(); } }, label);
      segButtons.push(b);
      seg.append(b);
    }
    drawAuth();

    // Advanced options
    const jump = h("select", { class: "input" }, h("option", { value: "" }, "None"),
      data.servers.filter((s) => s.id !== editing?.id)
        .map((s) => h("option", { value: s.id, selected: s.id === editing?.jumpId }, `${s.name} (${s.host})`)));
    const keepalive = h("input", { class: "input", type: "number", min: 5, value: editing?.keepaliveSecs ?? 30 });
    const tags = h("input", { class: "input", value: editing?.tags.join(", ") ?? "", placeholder: "web, aws, client" });

    const error = h("p", { class: "form-error", role: "alert" });
    const form = h("form", { class: "stack lg", id: "server-form" },
      h("fieldset", {}, h("legend", {}, "1 · Server"),
        h("div", { class: "grid6" },
          field("Display name", name, "span3"), field("Group", group, "span3"),
          h("div", { class: "span6" }, newGroupRow),
          field("Host or IP", host, "span3"), field("Port", port, "span1"), field("User", user, "span2"))),
      h("fieldset", {}, h("legend", {}, "2 · Authentication"), seg, keyPanel, passPanel, agentPanel),
      h("details", { open: !!editing?.jumpId },
        h("summary", {}, "3 · Advanced options"),
        h("div", { class: "grid3" }, field("Jump host", jump), field("Keepalive (s)", keepalive), field("Tags", tags))),
      error,
    );

    const save = h("button", { class: "btn primary", type: "submit", form: "server-form" }, editing ? "Save" : "Save connection");
    const del = editing ? h("button", { class: "btn danger", type: "button" }, "Delete") : null;
    const close = modal(editing ? `Edit ${editing.name}` : "New SSH connection", form,
      h("div", { class: "row" }, del, h("span", { class: "grow" }),
        h("button", { class: "btn", type: "button", onclick: () => { close(); resolve(null); } }, "Cancel"), save),
      () => resolve(null), true);

    del?.addEventListener("click", async () => {
      if (!editing) return;
      if (!(await confirmDialog("Delete server", `Delete ${editing.name}? Its saved password will be deleted too.`, null, "Delete", true))) return;
      try { const d = await api.deleteServer(editing.id); close(); resolve(d); } catch (e) { error.textContent = String(e); }
    });

    form.addEventListener("submit", async (e) => {
      e.preventDefault();
      error.textContent = "";
      save.disabled = true;
      try {
        let current = data;
        let groupId = group.value;
        if (groupId === "__new") {
          if (!newGroupName.value.trim()) throw "Enter a name for the new group";
          current = await api.saveGroup({ id: "", name: newGroupName.value.trim(), color: newGroupColor });
          groupId = current.groups[current.groups.length - 1].id;
        }
        let auth: Auth;
        if (authKind === "key") {
          let keyId = keySelect.value;
          if (keyId === "__import") {
            if (!pemPath) throw "Choose the .pem file";
            current = await api.importKey(pemPath, pemName.value.trim() || "key", passphrase.value || null, rememberPass.checked);
            keyId = current.keys[current.keys.length - 1].id;
          }
          auth = { kind: "key", keyId };
        } else {
          auth = { kind: authKind };
        }
        const server: Server = {
          id: editing?.id ?? "", name: name.value.trim(), groupId, host: host.value.trim(),
          port: Number(port.value) || 22, user: user.value.trim(), auth,
          jumpId: jump.value || null,
          tags: tags.value.split(",").map((t) => t.trim()).filter(Boolean),
          keepaliveSecs: Number(keepalive.value) || 30,
        };
        const pw = authKind === "password" && savePassword.checked && password.value ? password.value : null;
        const d = await api.saveServer(server, pw);
        close();
        resolve(d);
      } catch (err) {
        error.textContent = String(err);
        save.disabled = false;
      }
    });
  });
}

/** Scrollable font list with search. */
function fontPicker(label: string, fonts: FontInfo[], mono: boolean, selected: () => string, pick: (f: string) => void, defaultFont: string) {
  let query = "";
  let onlyMono = mono;
  const count = h("span", { class: "muted small" });
  const list = h("div", { class: "font-list", role: "radiogroup", "aria-label": label });
  const draw = () => {
    const q = query.toLowerCase();
    const items = fonts.filter((f) => (!onlyMono || f.monospace) && (!q || f.family.toLowerCase().includes(q)));
    count.textContent = `${items.length} fonts`;
    list.replaceChildren(...items.map((f) => {
      const on = f.family === selected();
      const bundled = BUNDLED_FONTS.some((b) => b.family === f.family);
      return h("button", { type: "button", role: "radio", "aria-checked": String(on), class: on ? "font-item on" : "font-item",
        style: `font-family:${fontStack(f.family, f.monospace)}`, onclick: () => { pick(f.family); draw(); } },
        h("span", { class: "tick" }, on ? icon("check") : null),
        h("span", { class: "fname" }, f.family),
        h("span", { class: "ftag" }, f.family === defaultFont ? "Default" : bundled ? "Bundled" : !f.monospace && mono ? "Proportional" : ""));
    }));
    if (!items.length) list.append(h("p", { class: "muted pad" }, "No font matches the search."));
  };
  const search = h("input", { class: "bare", placeholder: "Search installed fonts…", "aria-label": `Search ${label}`,
    oninput: (e: Event) => { query = (e.target as HTMLInputElement).value; draw(); } });
  const monoToggle = mono ? h("label", { class: "check small" },
    h("input", { type: "checkbox", checked: true, onchange: (e: Event) => { onlyMono = (e.target as HTMLInputElement).checked; draw(); } }),
    "Monospaced only") : null;
  draw();
  return h("div", { class: "font-picker" }, h("div", { class: "font-search" }, search, monoToggle, count), list);
}

/** Typography settings with live preview. `preview` applies without saving. */
export async function settingsDialog(data: Data, preview: (s: Settings) => void): Promise<Data | null> {
  const system = await api.listFonts().catch(() => [] as FontInfo[]);
  const all = [...BUNDLED_FONTS, ...system.filter((f) => !BUNDLED_FONTS.some((b) => b.family === f.family))];
  const original = { ...data.settings };
  const s: Settings = { ...data.settings };

  return new Promise((resolve) => {
    const sample = h("pre", { class: "font-sample" },
      "ubuntu@api-prod-01:~$ cat config.js\nif (port !== 22 && host => 0) {\n  retry <= 3 || log(\"0O 1lI |\")\n}");
    const update = () => {
      sample.style.fontFamily = fontStack(s.monoFont, true);
      sample.style.fontSize = `${s.monoSize}px`;
      sample.style.lineHeight = String(s.lineHeight);
      sample.style.fontWeight = String(s.fontWeight);
      preview(s);
    };
    const range = (label: string, min: number, max: number, step: number, get: () => number, set: (v: number) => void, unit = "") => {
      const out = h("output", {}, `${get()}${unit}`);
      const input = h("input", { type: "range", min, max, step, value: get(),
        oninput: (e: Event) => { set(Number((e.target as HTMLInputElement).value)); out.textContent = `${get()}${unit}`; update(); } });
      return h("label", { class: "range" }, h("span", {}, label), input, out);
    };
    const weight = h("select", { class: "input", onchange: (e: Event) => { s.fontWeight = Number((e.target as HTMLSelectElement).value); update(); } },
      h("option", { value: 400, selected: s.fontWeight === 400 }, "Normal (400)"),
      h("option", { value: 500, selected: s.fontWeight === 500 }, "Medium (500)"));

    const body = h("div", { class: "settings" },
      h("section", { class: "stack" }, h("h3", {}, "Interface"),
        fontPicker("interface font", all, false, () => s.uiFont, (f) => { s.uiFont = f; update(); }, DEFAULT_SETTINGS.uiFont),
        range("Size", 12, 16, 1, () => s.uiSize, (v) => (s.uiSize = v), " px")),
      h("section", { class: "stack" }, h("h3", {}, "Terminal"),
        fontPicker("terminal font", all, true, () => s.monoFont, (f) => { s.monoFont = f; update(); }, DEFAULT_SETTINGS.monoFont),
        h("div", { class: "grid2" },
          range("Size", 10, 22, 1, () => s.monoSize, (v) => (s.monoSize = v), " px"),
          range("Line height", 1, 2, 0.05, () => s.lineHeight, (v) => (s.lineHeight = v)),
          field("Weight", weight))),
      h("section", { class: "stack" }, h("h3", {}, "Preview"), sample),
    );
    update();

    const close = modal("Typography", body, h("div", { class: "row" },
      h("button", { class: "btn", onclick: async () => { close(); resolve(await api.saveSettings({ ...DEFAULT_SETTINGS })); } }, "Reset to defaults"),
      h("span", { class: "grow" }),
      h("button", { class: "btn", onclick: () => { close(); preview(original); resolve(null); } }, "Cancel"),
      h("button", { class: "btn primary", onclick: async () => { close(); resolve(await api.saveSettings(s)); } }, "Save"),
    ), () => { preview(original); resolve(null); }, true);
  });
}
