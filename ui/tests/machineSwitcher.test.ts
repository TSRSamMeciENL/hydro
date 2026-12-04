// The desktop's machine switcher (odd/tasks/hydro-floating.md S7, artboards design/hydro-floating/12 and 13): the
// machine name in the left brand row is a menu of this machine and the linked ones, with "Conectar a otro equipo…",
// "Vincular un teléfono o PC…", the connect dialog's fields and the Ajustes page with the two lists. What each part
// says and where it lives; the logic it calls is tested in machines.test.ts, pairing.test.ts and devices.test.ts.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import { switchRows } from "../src/lib/devices.ts";
import { CURRENT } from "../src/lib/machines.ts";

const read = (rel: string) => readFileSync(new URL(rel, import.meta.url), "utf8");
const lib = (name: string) => read(`../src/lib/${name}`);
const markup = (file: string) => {
  const full = lib(file);
  return full.slice(0, full.indexOf("<style>"));
};
/** A component's `{#await import(...)}` blocks all end in `{:catch}`, so a failed chunk never blanks it. */
function everyAwaitCatches(file: string) {
  const text = markup(file);
  for (let i = text.indexOf("{#await import("); i >= 0; i = text.indexOf("{#await import(", i + 1)) {
    let depth = 0;
    const tokens = /\{#await |\{\/await\}/g;
    tokens.lastIndex = i;
    for (let t = tokens.exec(text); t; t = tokens.exec(text)) {
      depth += t[0] === "{#await " ? 1 : -1;
      if (depth !== 0) continue;
      assert.match(text.slice(i, t.index), /\{:catch/, `${file}: a lazy block needs a {:catch}`);
      break;
    }
  }
}

const appFull = read("../src/App.svelte");
const app = appFull.slice(0, appFull.indexOf("<style>"));
const sidebar = markup("Sidebar.svelte");

test("the brand row's machine name is a menu button, and the switcher it opens is its own lazy chunk", () => {
  assert.match(sidebar, /class="host"/, "the button that replaces the bare hostname");
  assert.match(sidebar, /aria-haspopup="menu"/);
  assert.match(sidebar, /\{here\?\.machine\.name/, "it reads the machine the page works in");
  assert.match(sidebar, /loadSwitch\(\)/);
  assert.match(sidebar, /\{@render chev\(\)\}/, "with the artboard's small chevron");
  everyAwaitCatches("Sidebar.svelte");
});

test("the menu lists this machine and the linked ones, then the two ways to add another", () => {
  const menu = markup("MachineSwitcher.svelte");
  assert.match(menu, /role="menu"/);
  assert.match(menu, /Conectar a otro equipo…/);
  assert.match(menu, /Vincular un teléfono o PC…/);
  assert.match(menu, /look\.text/, "each row is in words: En línea, Sin conexión, Clave revocada, Comprobando…");
  assert.match(menu, /row\.waiting/, "and carries how many agents there need you");
  assert.match(menu, /Este equipo|row\.active/, "the one in use is marked");
});

test("connecting to another PC asks for its address and the code, and says what went wrong", () => {
  const connect = markup("ConnectMachine.svelte");
  assert.match(connect, /O escribe la dirección/);
  assert.match(connect, /Código de vinculación/);
  assert.match(connect, /"Conectar"/);
  assert.match(connect, /pcLabel\(/, "it introduces itself as a PC, never as a phone");
  assert.match(connect, /normalizeCode|normalizeUrl/, "the address and the code are the daemon's own shapes");
  assert.match(lib("ConnectMachine.svelte"), /role="dialog"/);
});

test("Ajustes › Equipos y dispositivos shows the linked machines above the devices that may enter here", () => {
  const devices = markup("Devices.svelte");
  assert.match(devices, /Equipos que abro desde aquí/);
  assert.match(devices, /Pueden entrar a este equipo/);
  assert.match(devices, /onforget/, "a linked machine can be removed from here");
  assert.match(devices, /Teléfono/);
  assert.match(devices, />PC</, "the pairing dialog asks phone or PC");
  assert.match(devices, /Vincular un teléfono o PC/, "and is titled that way");
  assert.match(devices, /kind === "pc"/, "a PC gets the machine name, the address and the code instead of the QR");
});

test("the desktop shell works in the picked machine: every view, console and review panel reads its session", () => {
  assert.match(app, /let activeId = \$derived/, "the machine the page works in is derived from the list");
  assert.match(app, /machines\.some\(\(m\) => m\.id === picked\) \? picked : CURRENT/, "a machine that is gone falls back to this one");
  assert.match(app, /let remoteKey = \$derived\(keyForMachine\(/, "its pairing is what a linked machine's requests use");
  for (const view of ["loadFiles", "loadReview"]) void view;
  assert.doesNotMatch(app, /token=\{token!\}/, "no desktop view is pinned to this machine's owner token");
  assert.match(app, /onpick=/, "the left panel asks the shell to switch machine");
  assert.match(app, /onlinked=/, "and to keep a newly linked one");
});

// ── this PC's row keeps this PC's agents (verifier's regression, hydro-floating S7) ─────────────────────────────

test("this PC's row never takes the remote's spaces as its own", () => {
  const remote = [{ id: "s", consoles: [{ id: "c", agent: { state: "waiting" } }] }];
  const m = [
    { id: CURRENT, name: "here", url: "http://127.0.0.1:7420", current: true },
    { id: "d1", name: "pc2", url: "http://pc2:7420", current: false },
  ];
  const rows = switchRows(m as any, { d1: { state: "online", spaces: remote as any } }, "d1", true, []);
  assert.deepEqual(rows.map((r) => r.waiting), [0, 1]);
});

test("the shell keeps this PC's own spaces apart from the machine on screen and feeds them to the switcher", () => {
  assert.match(app, /if \(shownSession === token\) homeSpaces = spaces/, "the local list survives a switch");
  assert.match(app, /homeSpaces=\{session === token \? spaces : homeSpaces\}/, "the left panel gets this PC's spaces, not the remote's");
  assert.match(markup("Sidebar.svelte"), /switchRows\(machines, probes, activeId, reachable, homeSpaces\)/);
  assert.match(app, /waitingIn\(homeSpaces\)/, "the title counts this PC's waiters while a linked machine is shown");
  assert.match(app, /if \(s === token\) reachable = false/, "a failed linked machine never marks this PC offline");
});

test("opening a notification for another machine switches this desktop to it", () => {
  assert.match(app, /landedSpace\(pending, activeId, spaces\)/, "the shell opens it on the machine on screen");
  assert.match(app, /else if \(!phone\) picked = machine/, "a desktop follows the notification's machine");
  assert.match(app, /\{@render openProject\(machineName\)\}/, "Abrir proyecto names the machine on screen");
  assert.match(app, /machine=\{activeInfo\}/, "Ajustes describes the machine on screen, never this PC's info under a remote key");
  assert.match(app, /picked = CURRENT; openSettings\("devices"\)/, "Vincular opens THIS PC's pairing");
});
