// S6 (T6): the "+" asks with the two-item menu (NewMenu.svelte), mounted from the dialog's lazy chunk like the console
// kind dialog, and App starts the default of whichever kind was picked. Node has no DOM, so this pins that wiring.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
const kind = read("../src/lib/consoleKind.ts");
const app = read("../src/App.svelte");

test("consoleKind.ts exposes the two-item question, mounted once like the console kind dialog", () => {
  assert.match(kind, /export async function pickNewKind\(anchor: HTMLElement \| null, sheet = false\): Promise<PlusPick>/);
  // The two answers are consoleCommands' own type: one definition for the menu, Ajustes and App.
  assert.match(kind, /export type \{ PlusPick \};/);
  assert.match(kind, /ask \?\?= mount\(NewMenu, \{ target: document\.body \}\);/);
  assert.match(kind, /return ask\.open\(anchor, sheet\);/);
  // The old kind menu stays as it is: the right-click list is now the two-item one, the chooser keeps its own chunk.
  assert.match(kind, /export async function pickConsoleKind\(/);
});

test("App starts the main console or agent the person picked, in the active space", () => {
  // A plain click follows Ajustes ("Preguntar" by default, or Agente / Consola at once); a right click (a long press on
  // a phone) asks the full list instead.
  assert.match(kind, /const action = m\.plusAction\(m\.plusMode\(store, machine\), false\);/);
  // The body of the default is that entry's own: its command, or the WSL body consoles always took.
  assert.match(kind, /return bodyOf\(m, store, machine, m\.defaultEntry\(entries, saved\)\);/);
  // An empty command comes back as its Spanish reason instead of a request.
  assert.match(kind, /return \{ error: \(e as Error\)\.message \};/);
  // App only calls that lazy chunk, and creates the console through the one route consoles come from.
  assert.match(app, /const started = await \(await import\("\.\/lib\/consoleKind"\)\)\.newConsoleBody\(at, \{ rightClick, longPress, phone \}, session!, api, machineKey\(\), localStorage\);/);
  assert.match(app, /"POST", `\/spaces\/\$\{space\.id\}\/consoles`/);
});
