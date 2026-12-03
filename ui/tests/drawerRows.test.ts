// The desktop drawer's compact standard (S3): a lone "Este equipo" heading is dropped, agents sit on one line with
// the most useful short detail, and the full detail stays in the row's tooltip.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { agentsHeading, agentRowDetail, showGroupHeading } from "../src/lib/drawerRows.ts";
import { branchLabel } from "../src/lib/sidebar.ts";

test("a lone 'Este equipo' group draws no heading row; a WSL distro keeps its heading even alone", () => {
  assert.equal(showGroupHeading(1, null), false, "one Windows group: no heading");
  assert.equal(showGroupHeading(1, "Ubuntu-24.04"), true, "one WSL distro still says which distro it is");
  assert.equal(showGroupHeading(2, null), true, "This computer beside a distro keeps its heading");
  assert.equal(showGroupHeading(3, "Debian"), true, "any group beside others keeps its heading");
  assert.equal(showGroupHeading(0, null), false, "no groups: nothing to head");
});

test("the agents section names the machine only when the drawer lists more than one machine group", () => {
  assert.equal(agentsHeading(1), "AGENTES");
  assert.equal(agentsHeading(0), "AGENTES");
  assert.equal(agentsHeading(2), "AGENTES · ESTE EQUIPO");
  assert.equal(agentsHeading(3), "AGENTES · ESTE EQUIPO");
});

test("an agent row's one-line detail: its activity and how long ago it said so", () => {
  assert.deepEqual(agentRowDetail({ text: "Editing Drawer.svelte", since: "2026-11-25T11:58:00Z" }, "api-work", "2 min"), {
    detail: "Editing Drawer.svelte · 2 min",
    title: "Editing Drawer.svelte · 2 min",
  });
  assert.deepEqual(agentRowDetail({ text: "Bash: npm test", since: "2026-11-25T11:59:45Z" }, "api-work", "15 s"), {
    detail: "Bash: npm test · 15 s",
    title: "Bash: npm test · 15 s",
  });
});

test("without activity (or with a blank one) the detail is the console's label; without a time, no separator", () => {
  assert.deepEqual(agentRowDetail({ text: "Run tests", since: "2026-11-25T11:58:00Z" }, "api-work", ""), {
    detail: "Run tests",
    title: "Run tests",
  });
  assert.deepEqual(agentRowDetail(null, "api-work", "2m"), { detail: "api-work · 2m", title: "api-work · 2m" });
  assert.deepEqual(agentRowDetail(undefined, "pwsh", ""), { detail: "pwsh", title: "pwsh" });
  assert.deepEqual(agentRowDetail({ text: "   ", since: "2026-11-25T11:58:00Z" }, "api-work", "2m"), {
    detail: "api-work · 2m",
    title: "api-work · 2m",
  });
});

// The user's later rule: "cuando haga lo del sidebar del menu que no pierda el nombre de la rama porque si usan eso"
// (odd/tasks/desktop-ux-batch.md S3). Every project row keeps its branch visible in the compact drawer; truncation is
// the only allowed loss, with the whole name in the row's title.
test("every project row draws its branch, with the whole name in its title", () => {
  const src = readFileSync(new URL("../src/lib/Drawer.svelte", import.meta.url), "utf8");
  assert.match(src, /\{#if br\.text\}<span class="br" title=\{br\.title\}>\{br\.text\}<\/span>\{\/if\}/);
  const style = (src.match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1].replace(/\/\*[\s\S]*?\*\//g, "");
  const rules = style.split("}").filter((rule) => /(?:^|[\s,>+~])\.br(?![\w-])/.test(rule.split("{")[0]));
  assert.ok(rules.length > 0, "the branch has its own rules");
  for (const rule of rules) assert.doesNotMatch(rule, /visibility\s*:\s*hidden|display\s*:\s*none|opacity\s*:\s*0/, rule.trim());
  assert.match(style, /\.br \{[^}]*text-overflow: ellipsis/, "a long branch truncates with an ellipsis");
  assert.deepEqual(branchLabel("feat/migracion-de-datos"), { text: "feat/migracion-de-datos", title: "Rama feat/migracion-de-datos" });
});

// T9 defect B3 (S8): the left project rows were 40 px with 14 px text while the right tree rows are 26 px and 13 px,
// and the project filter only showed from 9 projects while artboard 01 (S8) always draws it.
const drawerSrc = () => readFileSync(new URL("../src/lib/Drawer.svelte", import.meta.url), "utf8");
const drawerStyle = () => ((drawerSrc().match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1]).replace(/\/\*[\s\S]*?\*\//g, "");

test("left project rows share the right tree's --tree-row height, 13 px text and an 18 px tile (S8)", () => {
  const style = drawerStyle();
  const row = style.match(/\.spaces \.nav-item \{[^}]*\}/)?.[0] ?? "";
  assert.match(row, /height: var\(--tree-row\)/, "the row is the right tree's 26 px");
  assert.match(row, /font: 13px\/20px var\(--font\)/, "and its text the same 13 px");
  const tile = style.match(/\.av \{[^}]*\}/)?.[0] ?? "";
  assert.match(tile, /width: 18px/, "the tile is the artboard's 18 px");
  assert.match(tile, /height: 18px/);
});

test("the project filter is always drawn, shaped like the right panel's search field (S8)", () => {
  const src = drawerSrc();
  assert.doesNotMatch(src, /showsProjectFilter/, "no visibility rule is left");
  const markup = src.slice(0, src.indexOf("<style>"));
  assert.match(markup, /<label class="filter">[\s\S]*?placeholder="Filtrar proyectos"/, "the field is a labelled search box");
  assert.doesNotMatch(markup, /\{#if [^}]*\}\s*<label class="filter">/, "nothing hides it any more");
  const filter = drawerStyle().match(/(?:^|\s)\.filter \{[^}]*\}/)?.[0] ?? "";
  assert.match(filter, /height: 30px/, "the mockup's search field height");
  assert.match(filter, /border: 1px solid var\(--panel-line\)/, "and its panel edge");
  assert.match(filter, /background: var\(--search-bg\)/, "on the field tone");
  assert.match(markup, /<kbd>Ctrl K<\/kbd>/, "with its shortcut at the right");
});
