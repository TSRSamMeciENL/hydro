import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

// The overlay layers of design/hydro-sidebar 03 (S5). Node has no DOM here, so these tests pin the contract the
// components implement: one Escape rule in the capture phase over a shared `data-layer` stack, and the dialog recipe.
const src = (name: string) => readFileSync(new URL(`../src/lib/${name}.svelte`, import.meta.url), "utf8");
const code = (name: string) => src(name).replace(/<!--[\s\S]*?-->/g, "");

const sheet = code("Sheet");
const ask = code("Ask");
const layers = ["Ask", "ConsoleKind", "ConsoleMenu", "Devices"].map((n) => [n, code(n)] as const);

test("one Escape rule for every layer: capture phase, and only the last data-layer answers it", () => {
  // Sheet owns the shared predicate: the top layer is the last `[data-layer]` element in the document.
  assert.match(sheet, /export const isTopLayer = \(el\?: HTMLElement\) =>/, "Sheet exports the top-layer predicate");
  assert.match(sheet, /querySelectorAll\("\[data-layer\]"\)/, "the stack is read from the document");
  assert.match(sheet, /\]\.(at\(-1\)|pop\(\)) === el/, "the last layer is the top one");
  assert.match(sheet, /<svelte:window onkeydowncapture=\{onKey\} \/>/, "Sheet listens in the capture phase");
  assert.match(sheet, /data-layer/, "a sheet marks its own element");

  for (const [name, text] of layers) {
    assert.match(text, /import \{ isTopLayer \} from "\.\/Sheet\.svelte";/, `${name} shares the top-layer rule`);
    assert.match(text, /isTopLayer\(box\)/, `${name} only answers Escape when it is on top`);
    assert.match(text, /data-layer/, `${name} marks its layer`);
  }
  // Ask, ConsoleKind, ConsoleMenu and Devices all answer Escape before the console and the views see it.
  for (const [name, text] of [["Ask", ask], ...layers.filter(([n]) => n !== "Devices")]) {
    assert.match(text, /<svelte:window onkeydowncapture=/, `${name} captures Escape`);
  }
});

test("no overlay closes on Escape while bubbling (the bug of the audit: Sheet vs Ask)", () => {
  for (const name of ["Sheet", "Ask", "ConsoleKind", "ConsoleMenu", "Devices"]) {
    const text = code(name);
    assert.doesNotMatch(text, /<svelte:window onkeydown=\{/, `${name} does not listen on the bubble phase`);
  }
});

test("Ask is a standard dialog: 48 px header with a close button that cancels, actions right", () => {
  // The header: the title and the × in one 48 px row.
  assert.match(ask, /<div class="head">\s*<h2 id="ask-title">\{question\.title\}<\/h2>/);
  assert.match(ask, /class="head"[\s\S]*?aria-label="Cancelar" title="Cancelar · Esc" onclick=\{\(\) => answer\(false\)\}/, "the × cancels the question");
  assert.match(ask, /\.head \{[^}]*height: 48px;/, "the header is 48 px");
  assert.match(ask, /\.head \{[^}]*border-bottom: var\(--hair\)/, "the header sits over a hairline");
  // Both buttons: Cancel (text) then the confirm (filled or danger), at the right.
  const actions = ask.slice(ask.indexOf('<div class="actions">'), ask.indexOf("</div>", ask.indexOf("</button>", ask.indexOf('<div class="actions">'))));
  assert.match(actions, /class="btn text"[\s\S]*?>Cancelar</);
  assert.match(actions, /class="btn filled"[\s\S]*?>\{question\.confirm\}</);
  assert.ok(actions.indexOf("Cancelar") < actions.indexOf("question.confirm"), "secondary first, primary last");
  // The recipe: --surface-container, --r-md, --shadow-dialog and the shared scrim.
  assert.match(ask, /background: var\(--surface-container\)/);
  assert.match(ask, /border-radius: var\(--r-md\)/);
  assert.match(ask, /box-shadow: var\(--shadow-dialog\)/);
  assert.match(ask, /background: var\(--scrim\)/);
});

test("Ask confirms with Enter only while it is the top layer (an Ask over a sheet keeps the sheet)", () => {
  const onKey = ask.slice(ask.indexOf("function onKey("), ask.indexOf("onMount("));
  assert.match(onKey, /if \(!question \|\| !isTopLayer\(box\)\) return;/, "the guard comes first");
  assert.match(onKey, /keyAnswer\(e\.key\)/);
  assert.match(onKey, /e\.stopImmediatePropagation\(\)/, "a lower layer never sees the key");
});

test("a sheet shows the title row and its × on the phone too, not only in the dialog", () => {
  const titleRow = sheet.slice(sheet.indexOf('<div class="title">'), sheet.indexOf("{#if dialog}\n    <div class=\"body\">"));
  assert.match(titleRow, /aria-label="Cerrar" title="Cerrar · Esc" onclick=\{onclose\}/, "the × is always in the header");
  assert.doesNotMatch(sheet, /\.x \{ display: none; \}/, "no rule hides the × on a bottom sheet");
});
