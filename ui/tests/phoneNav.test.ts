// The phone's navigation after the user's report: "en movil la parte de consolas agentes y revision esta arriba,
// devuelve eso abajo y deja las pestañas nomas arriba. Cuando abres las pestañas de archivos en movil y vuelvo a la
// raiz para seguir abriendo pierdo las pestañas, necesito ver siempre las pestañas cuando navego entre archivos."
// Svelte files cannot be imported by node (references/ui-code.md), so these tests read the components' markup and
// scoped styles: the project's sections are a bottom navigation, and the open files strip stays above both the tree
// and the viewer.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = (name: string) => readFileSync(new URL(`../src/lib/${name}.svelte`, import.meta.url), "utf8");
/** The component's scoped styles, comments stripped (a comment may name a value without using it). */
const style = (name: string) => (src(name).match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1].replace(/\/\*[\s\S]*?\*\//g, "");

test("the project's sections are a bottom navigation, below the body and the key bar", () => {
  const markup = src("PhoneProject");
  const nav = markup.indexOf('<nav class="pnav"');
  assert.ok(nav > markup.indexOf('<div class="pbody">'), "the navigation follows the body");
  assert.ok(nav > markup.indexOf("{@render keyBar("), "the key bar sits above it");
  assert.doesNotMatch(markup, /class="ptabs"/, "the old row under the header is gone");
  assert.match(markup, /aria-label="Secciones del proyecto"/, "it names the project's sections");
  assert.ok(markup.indexOf('class="chips"') < markup.indexOf('class="viewport"'), "only the console chips stay above, at the top of the body");
});

test("the bottom navigation steps aside while the keyboard is up, as the app's phone nav does", () => {
  const markup = src("PhoneProject");
  const nav = markup.indexOf('<nav class="pnav"');
  const guard = markup.lastIndexOf("{#if !typing}", nav);
  assert.ok(guard > markup.indexOf('<div class="pbody">'), "the navigation is drawn only while not typing");
  assert.equal(markup.slice(guard, nav).trim(), "{#if !typing}", "the guard wraps the navigation");
});

test("the key bar leaves the safe area to the bottom navigation when both show", () => {
  const app = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");
  assert.match(app, /\.keys \{[^}]*padding: 4px 4px calc\(4px \+ env\(safe-area-inset-bottom\)\)/, "alone, the key bar still pads the safe area");
  assert.match(app, /\.keys\.above-nav \{ padding-bottom: 4px; \}/, "over the nav, the nav pads it");
  assert.match(src("PhoneProject"), /\{@render keyBar\(!typing\)\}/, "the project screen says when the nav takes that padding");
});

test("the open files strip sits above the explorer and the editor, so it stays while browsing the tree", () => {
  const markup = src("Files");
  const strip = markup.indexOf('class="otabs-row"');
  const explorer = markup.indexOf('<section class="explorer"');
  const editor = markup.indexOf('<section class="editor"');
  assert.ok(strip > 0, "Files draws the strip");
  assert.ok(strip < explorer, "the strip comes before the tree");
  assert.ok(strip < editor, "and before the editor");
  const editorBlock = markup.slice(editor, markup.indexOf("</section>", editor));
  assert.doesNotMatch(editorBlock, /otabs/, "the strip is no longer inside the editor");
  assert.match(markup, /\{#if !onopen && tabs\.length\}\s*<div class="otabs-row"/, "it hides while no file is open");
});

test("the narrow Files layout reserves the strip's row and swaps only the tree and the viewer", () => {
  const css = style("Files");
  assert.match(css, /\.files \{[^}]*grid-template-rows: auto minmax\(0, 1fr\)/, "a first row for the strip");
  assert.match(css, /\.otabs-row \{[^}]*grid-column: 2; grid-row: 1/, "desktop: over the editor column");
  assert.match(css, /\.explorer \{[^}]*grid-column: 1; grid-row: 1 \/ -1/, "desktop: the tree spans both rows");
  assert.match(css, /@container \(max-width: 760px\) \{[\s\S]*?\.otabs-row \{[^}]*grid-column: 1/, "narrow: the strip spans the screen");
  assert.match(css, /\.otabs \{[^}]*overflow-x: auto/, "the strip scrolls sideways");
});
