// Platform differences in the UI. On macOS, shortcuts use Cmd instead of Ctrl
// and the window keeps the native traffic-light buttons.

export const isMac = /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);

/** The main modifier is pressed: Cmd on macOS, Ctrl elsewhere. */
export function modKey(e: KeyboardEvent | MouseEvent): boolean {
  return isMac ? e.metaKey : e.ctrlKey;
}

/**
 * Shortcut label in the platform's style: `shortcut("Shift", "T")` gives
 * "⌘⇧T" on macOS and "Ctrl+Shift+T" elsewhere. The main modifier is implied.
 */
export function shortcut(...keys: string[]): string {
  if (!isMac) return ["Ctrl", ...keys].join("+");
  const symbols: Record<string, string> = { Shift: "⇧", Alt: "⌥", Ctrl: "⌃", Tab: "⇥" };
  return "⌘" + keys.map((k) => symbols[k] ?? k).join("");
}
