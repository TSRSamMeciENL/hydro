// S6 (T6) artboard design/hydro-floating/10-new-console-or-agent.html: the tab strip's "+" opens a small (150 px) menu
// with exactly two items — `>_` Consola and a robot Agente — and no command anywhere. Escape closes it and focus goes
// back to the "+". Node has no DOM here, so these tests pin the markup and the wiring the components implement.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = (name: string) => readFileSync(new URL(`../src/lib/${name}.svelte`, import.meta.url), "utf8");
const code = (name: string) => src(name).replace(/<!--[\s\S]*?-->/g, "");
const newMenu = code("NewMenu");
const tabs = code("TabStrip");
const app = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");
const kind = readFileSync(new URL("../src/lib/consoleKind.ts", import.meta.url), "utf8");

test("the menu offers exactly two items, a console and an agent, with their own small icons", () => {
  // Exactly two answers: no third command, no list of kinds.
  const markup = newMenu.slice(newMenu.indexOf("</script>"), newMenu.indexOf("<style>"));
  assert.equal([...markup.matchAll(/role="menuitem"/g)].length, 2, "two items, no more");
  const body = newMenu.slice(newMenu.indexOf("<script"), newMenu.indexOf("<style>"));
  // In order: Consola with the terminal glyph, then Agente with the robot.
  assert.ok(body.indexOf("Consola") < body.indexOf("Agente"), "Consola first, Agente second");
  assert.match(body, /<Icon name="i-terminal"[^>]*\/>\s*[^<]*Consola/, "the console item carries `>_`");
  assert.match(body, /<Icon name="i-bot"[^>]*\/>\s*[^<]*Agente/, "the agent item carries the robot");
  // Nothing about what each one runs: no command text in the menu.
  assert.doesNotMatch(body, /command|\.initial|startBody/, "the menu never shows a command");
});

test("the menu is the mockup's popover: a narrow dialog surface, its edge and elevation, 32 px rows", () => {
  const style = (newMenu.match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1];
  assert.match(style, /width: 156px/, "a narrow menu, as artboard 01 draws it");
  for (const token of ["--surface-container", "--panel-line", "--shadow-dialog", "--r-md", "--r-sm"]) assert.ok(style.includes(`var(${token})`), token);
  assert.match(style, /height: 32px/, "32 px items");
});

test("it is a keyboard-accessible menu: role menu, Escape closes it and focus returns to the +", () => {
  assert.match(newMenu, /role="menu"/);
  assert.match(newMenu, /aria-label="Nueva consola o agente"/);
  // The shared top-layer rule: only the menu on top answers Escape, before the console sees it.
  assert.match(newMenu, /import Sheet, \{ isTopLayer \} from "\.\/Sheet\.svelte";/);
  assert.match(newMenu, /isTopLayer\(box\)/);
  assert.match(newMenu, /<svelte:window onkeydowncapture=\{onKey\} \/>/);
  assert.match(newMenu, /data-layer/, "it marks its layer");
  // Escape and a pick both hand the focus back to the control that opened it.
  assert.match(newMenu, /before\?\.focus\?\.\(\{ preventScroll: true \}\)/, "focus returns");
  // Down/Up walk the two items, so it works with the keyboard only.
  assert.match(newMenu, /ArrowDown/);
  assert.match(newMenu, /ArrowUp/);
});

test("the + opens the menu, and a right click (Shift+F10, menu key) always asks", () => {
  // The "+" now says what it does and points at the menu.
  assert.match(tabs, /title=\{phone \? "Nueva consola o agente · mantener pulsado para elegir" : "Nueva consola o agente"\}/);
  assert.match(tabs, /aria-label="Nueva consola o agente"/);
  assert.match(tabs, /aria-haspopup=\{phone \? undefined : "menu"\}/);
  // A plain click hands the button as the anchor, so the menu opens under it.
  assert.match(tabs, /if \(!long\) onnew\(e\.currentTarget\);/);
  assert.match(tabs, /onnew: \(anchor\?: HTMLElement\) => void;/);
  // Right click and the menu key keep opening it: `plusAction` turns them into the menu whatever Ajustes says.
  assert.match(tabs, /oncontextmenu=\{\(e\) => \{\s*e\.preventDefault\(\);\s*if \(phone\) return;\s*onnewmenu\?\.\(e\.currentTarget\);/);
});

test("the new UI stays out of the first load: the menu is a lazy chunk, mounted on demand", () => {
  // App never imports the menu or its logic statically; both arrive with the dialog chunk `consoleKind.ts` mounts.
  assert.doesNotMatch(app, /import NewMenu from/, "the menu is not in the entry chunk");
  assert.doesNotMatch(app, /import \{ *[^}]*\} from "\.\/lib\/consoleCommands"/, "the settings logic is lazy too");
  assert.match(kind, /import NewMenu from "\.\/NewMenu\.svelte";/, "the dialog chunk owns the menu");
  assert.match(kind, /mount\(NewMenu, \{ target: document\.body \}\)/, "mounted once, on the first ask");
  assert.match(kind, /const m = await import\("\.\/consoleCommands"\)/, "the settings logic arrives with the ask");
});
