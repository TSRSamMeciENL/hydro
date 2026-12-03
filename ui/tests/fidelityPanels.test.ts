// The review panels and the phone project against design/hydro-floating artboards 01-04 and 08 (odd/tasks/
// hydro-floating-fidelity.md, T11 part B): the 44 px header shared with the drawer, the outline tree glyphs and
// chevrons at 14 px per level, the mockup's search field and footer, the Changes/History/PRs heads and rows, and the
// phone's cards. Svelte files cannot be imported by node (ui-code.md), so these read the components' markup and scoped
// styles and pin the values the artboards draw. Colours are read by token name only.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (rel: string) => readFileSync(new URL(rel, import.meta.url), "utf8");
const lib = (name: string) => read(`../src/lib/${name}.svelte`);
/** A component's own CSS, comments dropped (a comment may name a value without using it). */
const style = (name: string) => (lib(name).match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1].replace(/\/\*[\s\S]*?\*\//g, "");
const markup = (name: string) => lib(name).slice(0, lib(name).indexOf("<style>"));
/** The declarations of the first rule whose selector is exactly `sel`. */
const rule = (css: string, sel: string) => css.match(new RegExp(`(?:^|[\\s}])${sel.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")} \\{[^}]*\\}`))?.[0] ?? "";

// ── one header for the four review views, the drawer's brand row (S8) ───────────────────────────────────────────────

test("Archivos, Cambios, Historial and Pull requests share the drawer's 44 px header (S8, artboard 01 `.rhead`)", () => {
  for (const view of ["Files", "Changes", "History", "Pulls"]) {
    const head = rule(style(view), ".rhead");
    assert.match(head, /height: 44px/, `${view}: the brand row's height`);
    assert.match(head, /padding: 0 6px 0 14px/, `${view}: the drawer's header padding`);
    assert.match(head, /border-bottom: var\(--hair\)/, `${view}: its hairline`);
  }
  assert.match(markup("Files"), /<Icon name="i-folder" size=\{15\} \/>/, "Archivos: the folder glyph at 15 px");
  assert.match(markup("Changes"), /<Icon name="i-diff" size=\{15\} \/>/, "Cambios: the diff glyph");
  assert.match(markup("History"), /<Icon name="i-history" size=\{15\} \/>/, "Historial: the history glyph");
  assert.match(markup("Pulls"), /<Icon name="i-pr" size=\{15\} \/>/, "Pull requests: the PR glyph");
  for (const [view, title] of [["Changes", "Cambios"], ["History", "Historial"], ["Pulls", "Pull requests"]]) {
    assert.match(markup(view), new RegExp(`<b>${title}</b>`), `${view}: its title`);
  }
});

test("Archivos' head is the project's name between the folder glyph and today's actions (artboard 01)", () => {
  const m = markup("Files");
  assert.match(m, /<b class="pn" title=\{space\.name\}>\{space\.name\}<\/b>/, "the project's name replaces the old caps label");
  for (const icon of ["i-file-add", "i-folder-add", "i-more"]) {
    assert.match(m, new RegExp(`<Icon name="${icon}" size=\\{15\\} />`), `${icon} at 15 px, in the header`);
  }
  // The actions the mockup's three buttons leave out stay reachable, in the ⋯ menu.
  assert.match(m, /aria-haspopup="menu" aria-expanded=\{!!tools\}/, "the ⋯ opens its own menu");
  for (const item of ["Archivos abiertos", "Subir archivos", "Contraer todo", "Mostrar los archivos ignorados", "Ocultar los archivos ignorados"]) {
    assert.ok(m.includes(item), `the ⋯ menu keeps "${item}"`);
  }
  assert.match(m, /<input type="file" multiple hidden bind:this=\{picker\}/, "and uploading still uses the same field");
});

// ── the tree: outline glyphs, 14 px levels, no guides, no dots, no sizes (artboard 01) ───────────────────────────────

test("the files tree draws the mockup's glyphs: a folder that opens, file types, 12 px chevrons (artboard 01)", () => {
  const m = markup("Files");
  assert.match(m, /<Icon name=\{e\.dir \? \(row\.expanded \? "i-folder-open" : "i-folder"\) : fileIcon\(e\.path\)\} size=\{15\} \/>/, "a folder turns open, files keep their type icon");
  assert.match(m, /<Icon name=\{hit\.dir \? "i-folder" : fileIcon\(hit\.path\)\} size=\{15\} \/>/, "a search hit names a folder or a file");
  assert.match(m, /<Icon name=\{row\.expanded \? "i-chev-d" : "i-chev-r"\} size=\{12\} \/>/, "an outline chevron, not a text glyph");
  const chev = rule(style("Files"), ".row .chev");
  assert.match(chev, /width: 12px/, "the chevron column is 12 px wide");
  assert.match(chev, /color: var\(--outline\)/, "in the outline tone");
  assert.doesNotMatch(m, /[▸▾]/, "no text chevrons are left in the markup");
});

test("tree rows indent 14 px per level and carry no guides, dots or sizes (artboards 01, 15)", () => {
  const m = markup("Files");
  assert.match(m, /style:padding-left="\{8 \+ row\.depth \* 14\}px"/, "8 px plus 14 px per level, as the artboard's rows");
  assert.match(m, /style:padding-left="\{8 \+ depth \* 14\}px"/, "the name field follows the same rhythm");
  assert.doesNotMatch(m, /class="guide"/, "no indent guides are drawn");
  assert.doesNotMatch(m, /class="dotg/, "folders carry no change dot");
  assert.doesNotMatch(m, /class="size"/, "no file-size column");
  const css = style("Files");
  for (const gone of [".row .guide", ".dotg", ".size"]) assert.ok(!css.includes(`${gone} {`), `${gone} is gone from the styles`);
});

test("the files panel's search field is the drawer's, with its shortcut (S8, artboard 01 `.search`)", () => {
  const filter = rule(style("Files"), ".filter");
  assert.match(filter, /height: 30px/, "30 px, like the drawer's");
  assert.match(filter, /border: 1px solid var\(--panel-line\)/, "the panel hairline");
  assert.match(filter, /background: var\(--search-bg\)/, "and its inset tone");
  assert.match(filter, /border-radius: var\(--r-sm\)/, "r 8");
  const m = markup("Files");
  assert.match(m, /placeholder="Buscar archivos"/, "the field says what it does, in Spanish");
  assert.match(m, /<kbd>Ctrl K<\/kbd>/, "and carries the shortcut hint");
});

test("the files footer is the mockup's 34 px branch line with how much changed (artboard 01 `.rfoot`)", () => {
  const foot = rule(style("Files"), ".pfoot");
  assert.match(foot, /height: 34px/, "34 px");
  assert.match(foot, /font: 11\.5px\/16px var\(--mono\)/, "11.5 px mono");
  const m = markup("Files");
  assert.match(m, /<Icon name="i-branch" size=\{13\} \/>/, "the branch on its 13 px glyph");
  assert.match(m, /\{status\.files\.length\} cambio/, "and the number of changes");
});

// ── Cambios (artboard 02) ───────────────────────────────────────────────────────────────────────────────────────────

test("Cambios' head: the glyph, its title, the count, refresh and ⋯, with no summary box or section label (artboard 02)", () => {
  const m = markup("Changes");
  assert.match(m, /<b>Cambios<\/b>/, "the title");
  assert.match(m, /<span class="n">\{diff\.files\.length\}<\/span>/, "the count badge");
  assert.match(m, /<Icon name="i-refresh" size=\{15\} \/>/, "refresh");
  assert.match(m, /<Icon name="i-more" size=\{15\} \/>/, "and the ⋯ menu");
  assert.doesNotMatch(m, /class="summary"/, "the Rama/Cambios box is gone");
  assert.doesNotMatch(m, /class="sec label-s"/, "and the mono section label with it");
  assert.doesNotMatch(style("Changes"), /\.summary \{/, "its style too");
});

test("a changed file reads +N −N then its letter, and the footer totals them (artboard 02)", () => {
  const m = markup("Changes");
  assert.match(
    m,
    /<span class="meta"><span class="plus">\+\{f\.additions\}<\/span><span class="minus">−\{f\.deletions\}<\/span><span class="st \{mark\.tone\}">\{mark\.letter\}<\/span><\/span>/,
    "the meta order of the artboard",
  );
  assert.match(m, /<footer class="rfoot">/, "the panel's footer");
  assert.match(m, /<Icon name="i-branch" size=\{13\} \/>/, "on the branch glyph");
  assert.match(m, /<span class="plus">\+\{totals\.add\}<\/span><span class="minus">−\{totals\.del\}<\/span>/, "with the totals");
  assert.match(rule(style("Changes"), ".rfoot"), /height: 34px/, "at the footer height");
});

// ── Historial (artboard 03) ────────────────────────────────────────────────────────────────────────────────────────

test("Historial's head is its title, and the branch scope is the mockup's segmented pill (artboard 03)", () => {
  const m = markup("History");
  assert.match(m, /<b>Historial<\/b>/, "the title");
  assert.match(m, /<div class="segmented" role="group" aria-label="Qué historial mostrar">/, "one segmented control");
  assert.match(m, />Rama actual</, "with the current branch");
  assert.match(m, />Todas</, "or every branch");
  assert.match(m, /<span class="vs">frente a<\/span>/, "and the base it compares against");
  assert.doesNotMatch(m, /class="colhead"/, "the old tools row is gone");
});

test("a commit row is an 18 px agent tile, not the line-and-circles graph (artboard 03)", () => {
  const m = markup("History");
  assert.match(m, /<AgentIcon kind=\{agent\} label=\{agent\} size=\{18\} \/>/, "the agent's tile at 18 px");
  assert.match(m, /class="atile"/, "and a letter tile for a commit without an agent");
  assert.doesNotMatch(m, /class="node"/, "no graph node");
  assert.doesNotMatch(m, /class="line"/, "no graph line");
  const css = style("History");
  assert.doesNotMatch(css, /\.commit \.node \{/, "the node's style is gone");
  assert.doesNotMatch(css, /\.commit \.line \{/, "and the line's");
  assert.match(rule(css, ".atile"), /width: 18px; height: 18px/, "an 18 px tile");
});

// ── Pull requests (artboard 04) ────────────────────────────────────────────────────────────────────────────────────

test("Pull requests' head: GitHub on the external glyph and the reload beside it (artboards 04, 15)", () => {
  const m = markup("Pulls");
  assert.match(m, /<b>Pull requests<\/b>/, "the title");
  assert.match(m, /href="https:\/\/github\.com\/\{list\.repo\}\/pulls" target="_blank" rel="noopener noreferrer"/, "Abrir en GitHub opens the repository's PRs");
  assert.match(m, /<Icon name="i-external" size=\{15\} \/>/, "on the external glyph");
  assert.match(m, /<Icon name="i-refresh" size=\{15\} \/>/, "and the reload it had");
  assert.match(m, /<div class="segmented" role="group" aria-label="Estado de los PR">/, "the state filter is a segmented pill");
  for (const state of ["Abiertos", "Cerrados", "Todos"]) assert.ok(m.includes(`"${state}"`), state);
});

test("a PR row is its state glyph, the title, and the state in Spanish words (artboard 04)", () => {
  const m = markup("Pulls");
  assert.match(m, /name=\{pr\.state === "merged" \? "i-merge" : "i-pr"\} size=\{16\}/, "a merge glyph for a merged PR, else the PR one");
  for (const [tone, token] of [["open", "--done"], ["merged", "--merged"], ["closed", "--error"], ["draft", "--outline"]]) {
    assert.match(rule(style("Pulls"), `.pr .icon.${tone}`), new RegExp(`color: var\\(${token}\\)`), `${tone} reads ${token}`);
  }
  for (const word of ["abierto", "borrador", "fusionado", "cerrado"]) assert.ok(m.includes(word), `the row says ${word}`);
  assert.doesNotMatch(m, />\{pr\.state\}</, "never GitHub's English state");
  assert.match(m, /<footer class="rfoot">\{list\.repo\}<\/footer>/, "the repository sits in the footer");
});

// ── the phone's project screen and lists (artboard 08 screens 3-4) ──────────────────────────────────────────────────

test("the project tabs read at 12 px with a 6 px gap, and stay legible when the glyph sits over the label (S13, artboard 08)", () => {
  const tab = rule(style("PhoneProject"), ".ptabs button");
  assert.match(tab, /font-size: 12px/, "12 px text");
  assert.match(tab, /gap: 6px/, "a 6 px gap before the label");
  assert.match(tab, /height: 34px/, "still the 34 px tab");
  const narrow = style("PhoneProject").slice(style("PhoneProject").indexOf("@media (max-width: 389px)"));
  assert.match(narrow, /flex-direction: column/, "below 390 px the glyph stacks over the label");
  assert.doesNotMatch(narrow, /font-size: 10\.5px/, "and the label keeps its 12 px");
});

test("the phone's Revisión lists are 12 px cards on the panel surface (artboard 08 screen 4)", () => {
  for (const [view, row] of [["Changes", ".row"], ["Pulls", ".pr"]]) {
    const css = style(view);
    const phone = css.slice(css.indexOf("@media (max-width: 760px)"), css.indexOf("@media (max-width: 760px)") + 1400);
    assert.match(phone, /border-radius: var\(--r-md\)/, `${view}: the card radius`);
    assert.match(phone, /border: 1px solid var\(--panel-line\)/, `${view}: its hairline edge`);
    assert.match(phone, /background: var\(--panel-bg\)/, `${view}: on the panel surface`);
    assert.ok(phone.includes(`${row} {`) || phone.includes(`${row} `), `${view}: the row itself is the card`);
  }
});

// ── the symbols these panels draw exist in one of the sprites ───────────────────────────────────────────────────────

test("every symbol the review views draw is in the first-load or the fetched sprite (hydro-design rule 6)", () => {
  const sprites = read("../src/lib/Sprite.svelte") + read("../public/sprite-lazy.svg") + read("../src/lib/fileIcons.ts");
  for (const id of ["i-folder", "i-folder-open", "i-file-code", "i-file-text", "i-file-cog", "i-file", "i-chev-r", "i-chev-d", "i-refresh", "i-more", "i-panel-l", "i-eye", "i-diff", "i-history", "i-pr", "i-merge", "i-external", "i-files", "i-search", "i-branch"]) {
    assert.ok(sprites.includes(`id="${id}"`), `${id} is defined in the sprite`);
  }
});
