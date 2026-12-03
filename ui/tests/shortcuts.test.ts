// Desktop shortcuts (desktop-ux-batch S6): the VS Code keymap the user chose, per-device overrides in localStorage, one
// action per combination, and the terminal/editor rule — a plain Ctrl+letter keeps reaching the shell, while
// Ctrl+Shift, Ctrl+Alt, Ctrl+Tab and F-keys act even with a console or the editor focused.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  ACTIONS,
  actionFor,
  assign,
  clear,
  clearAll,
  comboOf,
  current,
  cycle,
  DEFAULTS,
  filesCommand,
  focusOf,
  keydown,
  keymap,
  label,
  onFilesCommand,
  overrides,
  STORAGE_KEY,
  swallowed,
  terminalKey,
  valid,
} from "../src/lib/shortcuts.ts";

type Mods = { code?: string; ctrlKey?: boolean; altKey?: boolean; shiftKey?: boolean; metaKey?: boolean };

/** A KeyboardEvent as the app sees it: `key` as the browser reports it, `code` for the keys a layout renames. */
function key(k: string, m: Mods = {}) {
  return { key: k, code: m.code ?? "", ctrlKey: !!m.ctrlKey, altKey: !!m.altKey, shiftKey: !!m.shiftKey, metaKey: !!m.metaKey };
}

/** The bit of localStorage the module uses. */
function memory(init: Record<string, string> = {}) {
  const items = new Map(Object.entries(init));
  return {
    getItem: (k: string) => items.get(k) ?? null,
    setItem: (k: string, v: string) => void items.set(k, v),
    removeItem: (k: string) => void items.delete(k),
  };
}

/** An element that matches the selectors in `node` and nothing else. */
const at = (node: string | null) => ({
  closest: (sel: string) => (node && sel.split(",").some((s) => s.trim() === node) ? {} : null),
});

const defaults = keymap({});

test("the default keymap is the VS Code set the user chose", () => {
  assert.deepEqual(DEFAULTS, {
    newConsole: "ctrl+shift+`",
    newFile: "ctrl+alt+n",
    gotoFile: "ctrl+p",
    nextConsole: "ctrl+tab",
    prevConsole: "ctrl+shift+tab",
    toggleSidebar: "ctrl+shift+b",
    filesSearch: "ctrl+shift+f",
  });
  assert.deepEqual(
    ACTIONS.map((a) => a.id),
    ["newConsole", "newFile", "gotoFile", "nextConsole", "prevConsole", "toggleSidebar", "filesSearch"],
  );
  assert.equal(ACTIONS.find((a) => a.id === "toggleSidebar")!.label, "Mostrar u ocultar el panel izquierdo");
});

test("a key press becomes one normalized combination, Backquote through its code", () => {
  assert.equal(comboOf(key("~", { code: "Backquote", ctrlKey: true, shiftKey: true })), "ctrl+shift+`");
  assert.equal(comboOf(key("`", { code: "Backquote" })), null, "a plain backquote is typing, not a shortcut");
  assert.equal(comboOf(key("b", { ctrlKey: true })), "ctrl+b");
  assert.equal(comboOf(key("B", { ctrlKey: true, shiftKey: true })), "ctrl+shift+b");
  assert.equal(comboOf(key("N", { ctrlKey: true, altKey: true })), "ctrl+alt+n");
  assert.equal(comboOf(key("Tab", { ctrlKey: true })), "ctrl+tab");
  assert.equal(comboOf(key("Tab", { ctrlKey: true, shiftKey: true })), "ctrl+shift+tab");
  assert.equal(comboOf(key("P", { metaKey: true })), "ctrl+p", "Cmd is Ctrl");
  assert.equal(comboOf(key("F5", { code: "F5" })), "f5");
  assert.equal(comboOf(key("+", { ctrlKey: true })), "ctrl+plus", "a plus is spelled out, never read as a separator");
  assert.equal(label("ctrl+plus"), "Ctrl + +");
  assert.equal(comboOf(key("b", {})), null, "a plain key is not a shortcut");
  assert.equal(comboOf(key("Shift", { shiftKey: true })), null, "a modifier alone names nothing");
  assert.equal(comboOf(key("Control", { ctrlKey: true })), null);
  assert.equal(comboOf(key("b", { ctrlKey: true, shiftKey: true, altKey: true })), "ctrl+alt+shift+b", "fixed modifier order");
});

test("a combination is written the way the user reads it", () => {
  assert.equal(label("ctrl+shift+`"), "Ctrl + Shift + `");
  assert.equal(label("ctrl+tab"), "Ctrl + Tab");
  assert.equal(label("ctrl+shift+tab"), "Ctrl + Shift + Tab");
  assert.equal(label("f5"), "F5");
  assert.equal(label("ctrl+alt+n"), "Ctrl + Alt + N");
});

test("a combination needs Ctrl, Alt or an F-key", () => {
  assert.equal(valid("ctrl+b"), true);
  assert.equal(valid("ctrl+shift+`"), true);
  assert.equal(valid("f5"), true);
  assert.equal(valid("b"), false);
  assert.equal(valid("shift+b"), false);
  assert.equal(valid("ctrl+"), false);
  assert.equal(valid("hyper+b"), false);
});

test("overrides merge over the defaults; unknown and broken entries are ignored", () => {
  const store = memory({ [STORAGE_KEY]: JSON.stringify({ toggleSidebar: "ctrl+alt+b", nope: "ctrl+k", newFile: "k", gotoFile: 5 }) });
  assert.deepEqual(overrides(store), { toggleSidebar: "ctrl+alt+b" });
  const map = current(store);
  assert.equal(map.toggleSidebar, "ctrl+alt+b");
  assert.equal(map.newFile, DEFAULTS.newFile);
  assert.equal(map.newConsole, DEFAULTS.newConsole);
  assert.deepEqual(current(memory({ [STORAGE_KEY]: "{not json" })), DEFAULTS);
  assert.deepEqual(current(memory({ [STORAGE_KEY]: "[]" })), DEFAULTS);
  assert.deepEqual(current(memory({})), DEFAULTS);
});

test("a combination used by another action is refused, names it and stores nothing", () => {
  const store = memory({});
  const r = assign(store, "newFile", "ctrl+shift+b");
  assert.equal(r.map.newFile, DEFAULTS.newFile);
  assert.equal(store.getItem(STORAGE_KEY), null);
  assert.match(r.error!, /Ctrl \+ Shift \+ B ya lo usa "Mostrar u ocultar el panel izquierdo"/);
});

test("a combination with no modifier is refused with a reason", () => {
  const store = memory({});
  const r = assign(store, "newFile", "n");
  assert.equal(r.map.newFile, DEFAULTS.newFile);
  assert.equal(store.getItem(STORAGE_KEY), null);
  assert.match(r.error!, /Ctrl, Alt o una tecla F/);
});

test("an assigned combination is the only thing stored, and a reset brings the default back", () => {
  const store = memory({});
  const r = assign(store, "toggleSidebar", "ctrl+alt+b");
  assert.equal(r.error, null);
  assert.equal(r.map.toggleSidebar, "ctrl+alt+b");
  assert.deepEqual(JSON.parse(store.getItem(STORAGE_KEY)!), { toggleSidebar: "ctrl+alt+b" });
  assert.equal(current(store).toggleSidebar, "ctrl+alt+b");
  const back = clear(store, "toggleSidebar");
  assert.equal(back.toggleSidebar, "ctrl+shift+b");
  assert.equal(store.getItem(STORAGE_KEY), null, "no override left: the device keeps no entry at all");
  assert.deepEqual(clear(memory({}), "newFile"), DEFAULTS, "a reset on a default is a no-op");
});

test("assigning an action its own default keeps no override at all", () => {
  const store = memory({ [STORAGE_KEY]: JSON.stringify({ newFile: "ctrl+alt+g" }) });
  const r = assign(store, "newFile", DEFAULTS.newFile);
  assert.equal(r.map.newFile, DEFAULTS.newFile);
  assert.equal(store.getItem(STORAGE_KEY), null);
});

test("reset all removes every override", () => {
  const store = memory({ [STORAGE_KEY]: JSON.stringify({ toggleSidebar: "ctrl+alt+b", newFile: "ctrl+alt+g" }) });
  assert.deepEqual(clearAll(store), DEFAULTS);
  assert.equal(store.getItem(STORAGE_KEY), null);
});

test("a plain Ctrl+letter goes to the shell in a console; Ctrl+Shift, Ctrl+Alt, Ctrl+Tab and F-keys act there", () => {
  assert.equal(actionFor(defaults, key("b", { ctrlKey: true }), "console"), null);
  assert.equal(actionFor(defaults, key("p", { ctrlKey: true }), "console"), null);
  assert.equal(actionFor(defaults, key("`", { code: "Backquote", ctrlKey: true }), "console"), null, "Ctrl+` alone is not the binding");
  assert.equal(actionFor(defaults, key("`", { code: "Backquote", ctrlKey: true, shiftKey: true }), "console"), "newConsole");
  assert.equal(actionFor(defaults, key("N", { ctrlKey: true, altKey: true }), "console"), "newFile");
  assert.equal(actionFor(defaults, key("Tab", { ctrlKey: true }), "console"), "nextConsole");
  assert.equal(actionFor(defaults, key("Tab", { ctrlKey: true, shiftKey: true }), "console"), "prevConsole");
  assert.equal(actionFor(defaults, key("F", { ctrlKey: true, shiftKey: true }), "console"), "filesSearch");
  assert.equal(actionFor(defaults, key("B", { ctrlKey: true, shiftKey: true }), "console"), "toggleSidebar", "S2: the panel folds with a console focused");
  assert.equal(actionFor(defaults, key("b", { ctrlKey: true }), "other"), null, "Ctrl+B is the shell's own letter again");
  assert.equal(actionFor(defaults, key("B", { ctrlKey: true, shiftKey: true }), "other"), "toggleSidebar");
});

test("inside a console Ctrl+Shift+P still opens Go to file while Go to file is Ctrl+P, as it does anywhere else", () => {
  assert.equal(actionFor(defaults, key("P", { ctrlKey: true, shiftKey: true }), "console"), "gotoFile");
  assert.equal(actionFor(defaults, key("P", { ctrlKey: true, shiftKey: true }), "other"), "gotoFile");
  const rebound = keymap({ gotoFile: "ctrl+shift+o" });
  assert.equal(actionFor(rebound, key("P", { ctrlKey: true, shiftKey: true }), "console"), null);
  assert.equal(actionFor(rebound, key("O", { ctrlKey: true, shiftKey: true }), "console"), "gotoFile");
});

test("an F-key bound to an action works in a console even without Ctrl", () => {
  const map = keymap({ filesSearch: "f4" });
  assert.equal(actionFor(map, key("F4", { code: "F4" }), "console"), "filesSearch");
  assert.equal(actionFor(map, key("F4", { code: "F4" }), "editor"), "filesSearch");
});

test("the file editor keeps its own Ctrl+S/F/G; Ctrl+Shift and Ctrl+Alt bindings act there", () => {
  assert.equal(actionFor(defaults, key("b", { ctrlKey: true }), "editor"), null);
  assert.equal(actionFor(defaults, key("s", { ctrlKey: true }), "editor"), null);
  assert.equal(actionFor(defaults, key("f", { ctrlKey: true }), "editor"), null);
  assert.equal(actionFor(defaults, key("g", { ctrlKey: true }), "editor"), null);
  assert.equal(actionFor(defaults, key("F", { ctrlKey: true, shiftKey: true }), "editor"), "filesSearch");
  assert.equal(actionFor(defaults, key("N", { ctrlKey: true, altKey: true }), "editor"), "newFile");
  assert.equal(actionFor(defaults, key("P", { ctrlKey: true, shiftKey: true }), "editor"), "gotoFile");
});

test("the focus is read from the element: xterm and the phone's field are a console, the editor its own", () => {
  assert.equal(focusOf(at(".xterm")), "console");
  assert.equal(focusOf(at(".direct")), "console");
  assert.equal(focusOf(at(".editor")), "editor");
  assert.equal(focusOf(at(null)), "other");
  assert.equal(focusOf(null), "other");
});

test("a combination a terminal would swallow is allowed, but the settings can say so", () => {
  assert.equal(swallowed("ctrl+b"), true);
  assert.equal(swallowed("ctrl+p"), true);
  assert.equal(swallowed("ctrl+shift+b"), false);
  assert.equal(swallowed("ctrl+alt+n"), false);
  assert.equal(swallowed("ctrl+tab"), false);
});

test("next and previous walk the active space's consoles and wrap", () => {
  const ids = ["a", "b", "c"];
  assert.equal(cycle(ids, "a", 1), "b");
  assert.equal(cycle(ids, "c", 1), "a");
  assert.equal(cycle(ids, "a", -1), "c");
  assert.equal(cycle(ids, null, 1), "a");
  assert.equal(cycle([], "a", 1), null);
});

test("a Files command reaches an open panel, or waits for the next one", () => {
  const got: string[] = [];
  const off = onFilesCommand((c) => got.push(c));
  filesCommand("search");
  assert.deepEqual(got, ["search"]);
  off();
  filesCommand("newfile");
  const later: string[] = [];
  onFilesCommand((c) => later.push(c));
  assert.deepEqual(later, ["newfile"]);
});

/** A host that records what the dispatcher asked the app to do. */
function host(over: Partial<Record<"ids" | "active" | "space" | "console" | "blocked", () => unknown>> = {}, calls: string[] = []) {
  return {
    calls,
    ids: () => ["a", "b", "c"],
    active: () => "a",
    space: () => true,
    console: () => true,
    blocked: () => false,
    newConsole: () => void calls.push("newConsole"),
    files: (c: string) => void calls.push(`files:${c}`),
    quick: () => void calls.push("quick"),
    pick: (id: string) => void calls.push(`pick:${id}`),
    panel: () => void calls.push("panel"),
    ...over,
  };
}

test("a bound key runs its action and is taken from the page; a plain Ctrl+letter in a console is not", () => {
  const h = host();
  assert.equal(keydown(key("b", { ctrlKey: true }), memory({}), null, h), false, "Ctrl+B is not bound any more");
  assert.equal(keydown(key("B", { ctrlKey: true, shiftKey: true }), memory({}), null, h), true);
  assert.deepEqual(h.calls, ["panel"]);
  assert.equal(keydown(key("B", { ctrlKey: true, shiftKey: true }), memory({}), at(".xterm"), h), true, "S2: it reaches a console too");
  assert.equal(keydown(key("N", { ctrlKey: true, altKey: true }), memory({}), at(".xterm"), h), true);
  assert.deepEqual(h.calls, ["panel", "panel", "files:newfile"]);
});

test("a bound key is still taken from the page when its action has nothing to do, so Ctrl+P never prints", () => {
  const h = host({ space: () => false });
  assert.equal(keydown(key("N", { ctrlKey: true, altKey: true }), memory({}), null, h), true);
  assert.deepEqual(h.calls, [], "with no project open, New file does nothing");
  const off = host({ console: () => false });
  assert.equal(keydown(key("p", { ctrlKey: true }), memory({}), null, off), true);
  assert.deepEqual(off.calls, [], "Go to file needs the console on screen");
});

test("a sheet on screen takes every shortcut key", () => {
  const h = host({ blocked: () => true });
  assert.equal(keydown(key("B", { ctrlKey: true, shiftKey: true }), memory({}), null, h), false);
  assert.deepEqual(h.calls, []);
});

test("next and previous pick the neighbouring console, and the settings' keymap is the one that runs", () => {
  const h = host();
  assert.equal(keydown(key("Tab", { ctrlKey: true }), memory({}), null, h), true);
  assert.equal(keydown(key("Tab", { ctrlKey: true, shiftKey: true }), memory({}), null, h), true);
  assert.deepEqual(h.calls, ["pick:b", "pick:c"]);
  const rebound = memory({ [STORAGE_KEY]: JSON.stringify({ nextConsole: "ctrl+shift+n" }) });
  const h2 = host();
  assert.equal(keydown(key("Tab", { ctrlKey: true }), rebound, null, h2), false, "the old combination stops working");
  assert.equal(keydown(key("N", { ctrlKey: true, shiftKey: true }), rebound, null, h2), true);
  assert.deepEqual(h2.calls, ["pick:b"]);
});

test("a key bound to an action is never sent to the shell, while Ctrl+Shift+P stays Go to file", () => {
  assert.equal(terminalKey(key("P", { ctrlKey: true, shiftKey: true }), memory({})), true);
  assert.equal(terminalKey(key("B", { ctrlKey: true, shiftKey: true }), memory({})), true, "the panel's own key is not the shell's");
  assert.equal(terminalKey(key("b", { ctrlKey: true }), memory({})), false);
  assert.equal(terminalKey(key("p", { ctrlKey: true }), memory({})), false);
});
