// Desktop shortcuts (desktop-ux-batch S6): the VS Code keymap the user chose, the per-device overrides Settings stores
// in localStorage, the rule that one combination runs one action, and the terminal rule — a plain Ctrl+letter keeps
// reaching the shell, while Ctrl+Shift, Ctrl+Alt, Ctrl+Tab and the F-keys act even with a console focused.
// No value imports: the node tests import this file directly (references/ui-code.md), so callers pass what they need in.
// App imports it as a lazy chunk and keeps only a tiny dispatcher in the first load, next to the 121.00 KiB budget.

/** The action a combination runs. */
export type Action = "newConsole" | "newFile" | "gotoFile" | "nextConsole" | "prevConsole" | "toggleSidebar" | "filesSearch";

/** What each action does, in the order Settings lists it: the two the user asked to start with, then the rest. */
export const ACTIONS: readonly { id: Action; label: string }[] = [
  { id: "newConsole", label: "Nueva consola" },
  { id: "newFile", label: "Nuevo archivo" },
  { id: "gotoFile", label: "Ir a un archivo" },
  { id: "nextConsole", label: "Consola siguiente" },
  { id: "prevConsole", label: "Consola anterior" },
  { id: "toggleSidebar", label: "Mostrar u ocultar el panel izquierdo" },
  { id: "filesSearch", label: "Buscar en Archivos" },
];

/** The user's choice (L2): the VS Code set, except the left panel's Ctrl+Shift+B (sidebar-redesign S2: a console owns
 * every plain Ctrl+letter, so folding the panel has to be a Ctrl+Shift one). A new device starts here. */
export const DEFAULTS: Readonly<Record<Action, string>> = {
  newConsole: "ctrl+shift+`",
  newFile: "ctrl+alt+n",
  gotoFile: "ctrl+p",
  nextConsole: "ctrl+tab",
  prevConsole: "ctrl+shift+tab",
  toggleSidebar: "ctrl+shift+b",
  filesSearch: "ctrl+shift+f",
};

/** Where this device keeps its overrides, and nothing else: a fresh device has no entry at all. */
export const STORAGE_KEY = "hydro.shortcuts";

/** The bit of `localStorage` this module uses, so a test can pass a plain object. */
export interface Store {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

/** The combinations this device changed, by action. */
export type Overrides = Partial<Record<Action, string>>;
/** Every action's combination: the defaults with this device's overrides on top. */
export type Keymap = Record<Action, string>;

type Keys = Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">;

/** Where the keyboard focus is: the two places that own keys of their own. */
export type Focus = "console" | "editor" | "other";

const MODS = ["ctrl", "alt", "shift"] as const;
const IS_FKEY = /^f([1-9]|1[0-9]|2[0-4])$/;
const MOD_KEYS = new Set(["control", "shift", "alt", "meta", "altgraph", "capslock", "numlock", "fn", "os", "hyper", "super", "symbol", "symbollock"]);

/** `event.key` names that a combination spells another way (a space and an arrow have no character). */
const NAMED: Record<string, string> = {
  " ": "space",
  spacebar: "space",
  arrowup: "up",
  arrowdown: "down",
  arrowleft: "left",
  arrowright: "right",
  pageup: "pageup",
  pagedown: "pagedown",
  insert: "insert",
  delete: "delete",
  backspace: "backspace",
  enter: "enter",
  escape: "escape",
  esc: "escape",
  tab: "tab",
  home: "home",
  end: "end",
  // A plus would be read as a separator; the combination spells it out.
  "+": "plus",
};

const KEY_LABEL: Record<string, string> = { "`": "`", plus: "+", space: "Space", tab: "Tab", escape: "Escape", enter: "Enter", up: "↑", down: "↓", left: "←", right: "→", pageup: "PageUp", pagedown: "PageDown", insert: "Insert", delete: "Delete", backspace: "Backspace", home: "Home", end: "End" };
const MOD_LABEL: Record<string, string> = { ctrl: "Ctrl", alt: "Alt", shift: "Shift" };

/** The combination a key press names, or null for a key that is not a shortcut (a plain key, a modifier alone). */
export function comboOf(e: Keys): string | null {
  const key = keyOf(e);
  if (!key) return null;
  const ctrl = e.ctrlKey || e.metaKey;
  if (!ctrl && !e.altKey && !IS_FKEY.test(key)) return null;
  return [...(ctrl ? ["ctrl"] : []), ...(e.altKey ? ["alt"] : []), ...(e.shiftKey ? ["shift"] : []), key].join("+");
}

/** The key of a press: a letter or a symbol from `key`, except where the layout renames it — Backquote names ` itself. */
function keyOf(e: Keys): string | null {
  if (e.code === "Backquote") return "`";
  const raw = e.key;
  if (!raw) return null;
  const lower = raw.toLowerCase();
  if (MOD_KEYS.has(lower)) return null;
  return NAMED[lower] ?? lower;
}

interface Parts {
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  key: string;
}

/** A stored combination split into its modifiers and its key; null when it is not one this app writes. */
function parts(combo: string): Parts | null {
  if (!combo) return null;
  const tokens = combo.split("+");
  const key = tokens.pop()!;
  if (!key) return null;
  const p: Parts = { ctrl: false, alt: false, shift: false, key };
  for (const t of tokens) {
    if (!(MODS as readonly string[]).includes(t)) return null;
    if (p[t as "ctrl" | "alt" | "shift"]) return null;
    p[t as "ctrl" | "alt" | "shift"] = true;
  }
  return p;
}

/** Whether a stored combination is one this app can use: a key plus Ctrl, Alt or an F-key. */
export function valid(combo: string): boolean {
  const p = parts(combo);
  return !!p && (p.ctrl || p.alt || IS_FKEY.test(p.key));
}

/** How the user reads a combination: `ctrl+shift+\`` is Ctrl + Shift + `. */
export function label(combo: string): string {
  const tokens = combo.split("+");
  const key = tokens.pop() ?? "";
  return [...tokens.map((t) => MOD_LABEL[t] ?? t), keyLabel(key)].join(" + ");
}

function keyLabel(key: string): string {
  if (KEY_LABEL[key]) return KEY_LABEL[key];
  if (IS_FKEY.test(key)) return key.toUpperCase();
  return key.length === 1 ? key.toUpperCase() : key;
}

function labelOf(action: Action): string {
  return ACTIONS.find((a) => a.id === action)?.label ?? action;
}

function isAction(key: string): key is Action {
  return ACTIONS.some((a) => a.id === key);
}

/** This device's overrides, as stored: unknown actions, broken combinations and a broken file are all ignored. */
export function overrides(store: Store): Overrides {
  let raw: string | null = null;
  try {
    raw = store.getItem(STORAGE_KEY);
  } catch {
    return {};
  }
  if (!raw) return {};
  let data: unknown;
  try {
    data = JSON.parse(raw);
  } catch {
    return {};
  }
  const out: Overrides = {};
  if (!data || typeof data !== "object" || Array.isArray(data)) return out;
  for (const [k, v] of Object.entries(data as Record<string, unknown>)) {
    if (isAction(k) && typeof v === "string" && valid(v)) out[k] = v;
  }
  return out;
}

/** The defaults with `ov` on top. */
export function keymap(ov: Overrides): Keymap {
  return { ...DEFAULTS, ...ov };
}

// The keymap of the last raw value read, so a key press never parses localStorage.
let cachedRaw: string | null | undefined;
let cachedMap: Keymap = { ...DEFAULTS };

/** This device's keymap, read once per stored value: what the dispatcher asks on every key press. */
export function current(store: Store): Keymap {
  let raw: string | null = null;
  try {
    raw = store.getItem(STORAGE_KEY);
  } catch {
    raw = null;
  }
  if (raw !== cachedRaw) {
    cachedRaw = raw;
    cachedMap = keymap(raw === null ? {} : overrides(store));
  }
  return cachedMap;
}

function write(store: Store, ov: Overrides): void {
  // Only overrides live here: a device that changed nothing keeps no entry at all.
  if (Object.keys(ov).length) store.setItem(STORAGE_KEY, JSON.stringify(ov));
  else store.removeItem(STORAGE_KEY);
}

/** The other action that already runs `combo`, if any. */
export function conflictOf(map: Keymap, combo: string, except: Action): Action | null {
  for (const a of ACTIONS) if (a.id !== except && map[a.id] === combo) return a.id;
  return null;
}

export const NO_MODIFIER = "Añade Ctrl, Alt o una tecla F: una tecla sola tiene que seguir llegando a la página.";

/**
 * Records `combo` for `action`. A combination another action already runs is refused with a message that names it, so
 * one key never runs two actions. Assigning the action its own default leaves no override behind.
 */
export function assign(store: Store, action: Action, combo: string): { map: Keymap; error: string | null } {
  const now = current(store);
  if (!valid(combo)) return { map: now, error: NO_MODIFIER };
  const other = conflictOf(now, combo, action);
  if (other) return { map: now, error: `${label(combo)} ya lo usa "${labelOf(other)}". Elige otra combinación.` };
  const ov = { ...overrides(store) };
  if (combo === DEFAULTS[action]) delete ov[action];
  else ov[action] = combo;
  write(store, ov);
  cachedRaw = undefined;
  return { map: current(store), error: null };
}

/** One action back to its default. */
export function clear(store: Store, action: Action): Keymap {
  const ov = { ...overrides(store) };
  delete ov[action];
  write(store, ov);
  cachedRaw = undefined;
  return current(store);
}

/** Every action back to its default: the device keeps no override at all. */
export function clearAll(store: Store): Keymap {
  write(store, {});
  cachedRaw = undefined;
  return current(store);
}

/** Whether a console swallows this one: a plain Ctrl+letter is a control character the shell reads. */
export function swallowed(combo: string): boolean {
  const p = parts(combo);
  return !!p && p.ctrl && !p.alt && !p.shift && /^[a-z]$/.test(p.key);
}

/** Whether an action on `combo` can run with a console (or the editor) focused: Ctrl+Shift, Ctrl+Alt, Ctrl+Tab, F-keys. */
function reachesTerminal(p: Parts): boolean {
  if (IS_FKEY.test(p.key)) return true;
  if (!p.ctrl) return false;
  return p.alt || p.shift || p.key === "tab";
}

/**
 * The action `e` runs with the focus where it is, or null. A console and the editor own their plain Ctrl+letter keys
 * (the shell's history, save, find), so only Ctrl+Shift, Ctrl+Alt, Ctrl+Tab and F-key bindings act there. Ctrl+Shift+P
 * keeps opening Go to file while Go to file is Ctrl+P, as it did before shortcuts were configurable.
 */
export function actionFor(map: Keymap, e: Keys, focus: Focus): Action | null {
  const combo = comboOf(e);
  if (!combo) return null;
  const p = parts(combo);
  const hit = ACTIONS.find((a) => map[a.id] === combo)?.id ?? null;
  if (hit && (!p || focus === "other" || reachesTerminal(p))) return hit;
  if (combo === "ctrl+shift+p" && map.gotoFile === "ctrl+p") return "gotoFile";
  return null;
}

/** Where the focus is: xterm's textarea and the phone's keyboard field are a console, the editor its own. */
export function focusOf(el: { closest(selector: string): unknown } | null | undefined): Focus {
  if (!el) return "other";
  if (el.closest(".xterm, .direct")) return "console";
  if (el.closest(".editor")) return "editor";
  return "other";
}

/** The console a Next/Previous shortcut goes to: one step around the active space's tabs, wrapping at both ends. */
export function cycle(ids: readonly string[], active: string | null, delta: number): string | null {
  if (!ids.length) return null;
  const i = active === null ? -1 : ids.indexOf(active);
  if (i < 0) return ids[0];
  return ids[(i + delta + ids.length) % ids.length];
}

/** What a shortcut asks the Files panel to do: focus its filter, or start a new file in the folder it shows. */
export type FilesCommand = "search" | "newfile";

let sink: ((c: FilesCommand) => void) | null = null;
const waiting: FilesCommand[] = [];

/** Asks the Files panel, mounting it first when it is not open yet: the command waits for it. */
export function filesCommand(c: FilesCommand): void {
  if (sink) sink(c);
  else waiting.push(c);
}

/** The Files panel's side: runs its command, and the one that was waiting for it. */
export function onFilesCommand(fn: (c: FilesCommand) => void): () => void {
  sink = fn;
  for (const c of waiting.splice(0)) fn(c);
  return () => {
    if (sink === fn) sink = null;
  };
}

/** What the app does for an action. Everything is read at the moment of the press, so the app passes its live state. */
export interface Host {
  /** The active space's console ids, and the one on screen. */
  ids(): readonly string[];
  active(): string | null;
  /** Whether a project is open, and whether the centre shows its console (Go to file needs that). */
  space(): boolean;
  console(): boolean;
  /** Settings or another sheet owns the keyboard: no shortcut runs. */
  blocked(): boolean;
  newConsole(): void;
  /** The Files panel's own actions; the app opens that panel and the panel takes the command. */
  files(cmd: FilesCommand): void;
  quick(): void;
  pick(id: string): void;
  panel(): void;
}

/** Runs one action on the app; with nothing to do (no project open, a hidden console) it does nothing at all. */
export function run(action: Action, h: Host): void {
  switch (action) {
    case "toggleSidebar":
      h.panel();
      return;
    case "gotoFile":
      if (h.space() && h.console()) h.quick();
      return;
    case "newConsole":
      if (h.space()) h.newConsole();
      return;
    case "newFile":
    case "filesSearch":
      if (h.space()) h.files(action === "newFile" ? "newfile" : "search");
      return;
    case "nextConsole":
    case "prevConsole": {
      const id = cycle(h.ids(), h.active(), action === "nextConsole" ? 1 : -1);
      if (id) h.pick(id);
    }
  }
}

/**
 * One desktop key press, decided and run here so the first load only holds the call. True when the combination is bound
 * to an action: the caller then keeps the browser's own default from running (`preventDefault`), bound or not actionable
 * — Ctrl+P must never open the print dialog, with or without a project open.
 */
export function keydown(e: Keys, store: Store, el: { closest(selector: string): unknown } | null, h: Host): boolean {
  if (h.blocked()) return false;
  const action = actionFor(current(store), e, focusOf(el));
  if (!action) return false;
  run(action, h);
  return true;
}

/** Whether xterm must let this key through to the app instead of sending it to the shell (the shortcut's action). */
export function terminalKey(e: Keys, store: Store): boolean {
  return actionFor(current(store), e, "console") !== null;
}
