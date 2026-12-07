// The user's new request on top of S6: "en el panel central al dar clic derecho debe preguntarte que consola abrir" and,
// on the phone, "al mantener el clic debe preguntar que consola deseas abrir". A right click (Shift+F10, the menu key)
// on the tab strip's "+" and a long press on the phone's "+" open the full list of Ajustes → "Consolas y agentes":
// Consolas first, Agentes after, every row with its icon and name and no command text, the default of each kind marked.
// The left click keeps today's behaviour (NewMenu's two answers, or the default directly). Node has no DOM here, so
// these tests pin the markup, the styles and the wiring the components implement.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = (name: string) => readFileSync(new URL(`../src/lib/${name}.svelte`, import.meta.url), "utf8");
const code = (name: string) => src(name).replace(/<!--[\s\S]*?-->/g, "");
const picker = code("ConsolePicker");
const newMenu = code("NewMenu");
const tabs = code("TabStrip");
const app = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");
const kind = readFileSync(new URL("../src/lib/consoleKind.ts", import.meta.url), "utf8");
const markup = (name: string) => {
  const text = code(name);
  return text.slice(text.indexOf("</script>"), text.indexOf("<style>"));
};

test("the picker asks ¿Qué consola abrir? with every entry of Ajustes, Consolas then Agentes", () => {
  const body = markup("ConsolePicker");
  assert.match(picker, /aria-label="¿Qué consola abrir\?"/, "the question the user asked for");
  // Both groups, in order, each with its heading in Spanish.
  assert.ok(body.indexOf('class="gh"') < body.indexOf('class="t"'), "a group heading precedes its rows");
  assert.match(picker, /group\.title/, "the headings are the groups' own: Consolas, Agentes");
  // Every row shows its icon and its name only, never the command it runs.
  assert.match(body, /<Icon name=\{entryIcon\(entry\)\}/, "each row carries its own icon");
  assert.match(body, /\{entry\.label\}/, "and the name Ajustes shows");
  assert.doesNotMatch(body, /entry\.command|\.initial|startBody/, "the menu never shows a command");
  // The default of each kind is marked.
  assert.match(body, /group\.defaultId === entry\.id/, "the default row is the marked one");
  assert.match(body, /<Icon name="i-check"/, "marked with a check");
  assert.match(picker, /label="Predeterminada"/, "and said in Spanish");
});

test("it is the mockup's menu: NewMenu's own surface, elevation, radii and 32 px rows", () => {
  const style = (picker.match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1];
  for (const token of ["--surface-container", "--panel-line", "--shadow-dialog", "--r-md", "--r-sm", "--hover"]) assert.ok(style.includes(`var(${token})`), token);
  assert.match(style, /height: 32px/, "32 px rows, like the two-item menu");
});

test("it is a keyboard-accessible menu: role menu, arrows, Escape and focus back to the +", () => {
  assert.match(picker, /role="menu"/);
  assert.match(picker, /role="group"/);
  assert.match(picker, /import Sheet, \{ isTopLayer \} from "\.\/Sheet\.svelte";/, "one escape rule for every layer");
  assert.match(picker, /isTopLayer\(box\)/);
  assert.match(picker, /<svelte:window onkeydowncapture=\{onKey\} \/>/);
  assert.match(picker, /data-layer/, "it marks its layer");
  assert.match(picker, /before\?\.focus\?\.\(\{ preventScroll: true \}\)/, "focus returns to the +");
  assert.match(picker, /ArrowDown/);
  assert.match(picker, /ArrowUp/);
  assert.match(picker, /tabindex="-1"/, "a roving focus inside the menu");
});

test("on the phone the same list is a bottom sheet with 48 px rows", () => {
  // The sheet is the shared Sheet, so the scrim, the 48 px title row and Escape behave as everywhere on the phone.
  assert.match(picker, /<Sheet title="¿Qué consola abrir\?" onclose=\{close\}>/);
  const style = (picker.match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1];
  assert.match(style, /height: 48px/, "48 px rows on touch");
});

test("a right click, Shift+F10 or the menu key on + asks the full list; a plain click keeps today's behaviour", () => {
  // The full list replaces the two-item menu only for the right click (and, on the phone, the long press).
  assert.match(kind, /pickEntry\(/, "the full list has its own question");
  assert.match(kind, /import ConsolePicker from "\.\/ConsolePicker\.svelte";/);
  assert.match(kind, /picker \?\?= mount\(ConsolePicker, \{ target: document\.body \}\)/, "mounted once, on the first ask");
  assert.match(kind, /picker\.open\(groups, \{ anchor, sheet \}\)/, "under the +, or as a sheet on the phone");
  // A plain click still runs Ajustes' rule and the two-item menu.
  assert.match(kind, /m\.plusAction\(m\.plusMode\(store, machine\), false\)/);
  assert.match(kind, /ask \?\?= mount\(NewMenu, \{ target: document\.body \}\);/);
  // The chosen row's own command becomes the body, and an empty one comes back as its Spanish reason.
  assert.match(kind, /return \{ body: m\.startBody\(store, machine, entry\) \};/);
});

test("the phone's + asks Agente or Consola on a tap and the full list on a long press", () => {
  // A tap is the desktop's left click: Ajustes' rule decides, and "Preguntar" is the two-item sheet.
  assert.match(kind, /ask\.open\(anchor, sheet\)/, "the two answers, as a sheet on the phone");
  assert.match(kind, /longPress \|\| \(!phone && rightClick\)/, "a long press always asks the full list");
  // App passes the click that happened and the phone flag; the old Windows/WSL sheet is gone from this path.
  assert.match(app, /const started = await \(await import\("\.\/lib\/consoleKind"\)\)\.newConsoleBody\(at, \{ rightClick, longPress, phone \}, session!, api, machineKey\(\), localStorage\);/);
  assert.match(app, /async function newConsole\(anchor\?: HTMLElement, rightClick = false, longPress = false\)/);
  assert.doesNotMatch(app, /\.consoleKind\(session!, s\)/, "the old sheet no longer opens the phone's +");
});

test("the phone's + is a 500 ms long press: no keyboard, no text selection, and a tap stays a tap", () => {
  assert.match(tabs, /onnewlong\?: \(anchor: HTMLElement\) => void;/);
  assert.match(tabs, /onpointerdown=\{phone \? startPress : undefined\}/);
  assert.match(tabs, /onpointerup=\{phone \? endPress : undefined\}/);
  assert.match(tabs, /onpointercancel=\{phone \? endPress : undefined\}/);
  assert.match(tabs, /onpointerleave=\{phone \? endPress : undefined\}/);
  // 500 ms, touch only, and the click that follows a long press never opens a second sheet.
  assert.match(tabs, /LONG_PRESS_MS = 500/);
  assert.match(tabs, /onnewlong\?\.\(el\)/);
  const style = (tabs.match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1];
  assert.match(style, /\.icon-btn\.add[^{]*\{[^}]*touch-action:/, "a long press never scrolls or selects");
  // The phone keeps wording that says what the button does.
  assert.match(tabs, /title=\{phone \? "Nueva consola o agente · mantener pulsado para elegir" : "Nueva consola o agente"\}/);
  // The phone's own context menu never covers the sheet: the add button cancels it before anything else.
  assert.match(tabs, /oncontextmenu=\{\(e\) => \{\s*e\.preventDefault\(\);\s*if \(phone\) return;/, "the native menu never opens");
});

test("the new UI stays out of the first load: the picker arrives with the dialog's lazy chunk", () => {
  assert.doesNotMatch(app, /import ConsolePicker from/, "the picker is not in the entry chunk");
  assert.doesNotMatch(app, /import \{[^}]*\} from "\.\/lib\/consoleCommands"/, "the settings logic is lazy too");
});
