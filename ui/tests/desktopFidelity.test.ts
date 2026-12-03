// The desktop app's chrome against artboard design/hydro-sidebar/01 (odd/tasks/sidebar-redesign.md S10): the left
// panel reaches the top of the frameless window and the title bar starts at its right edge, the centre console is not a
// framed card, console tabs follow the S4 scale with the project under the console name, an agent row shows the project
// before the console and never an empty second line, the review rail's labels fit and the title-bar search stays
// readable.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { LEFT_RAIL, RAIL, titleBarLeft } from "../src/lib/panels.ts";
import { agentRows } from "../src/lib/sidebar.ts";
import { agentLook } from "../src/lib/agentState.ts";
import type { AgentState, Console, Space } from "../src/lib/api.ts";

const src = (name: string) => readFileSync(new URL(`../src/${name}`, import.meta.url), "utf8");
/** A component's own CSS, comments dropped, so a declaration is read and not a comment about it. */
const style = (file: string) => ((src(file).match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1]).replace(/\/\*[\s\S]*?\*\//g, "");
const rule = (css: string, selector: string) => css.match(new RegExp(`${selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")} \\{[^}]*\\}`))?.[0] ?? "";
const markup = (file: string) => src(file).slice(0, src(file).indexOf("<style>"));

// ── the title bar starts at the panel's right edge ────────────────────────────────────────────────────────────────

test("the title bar starts at the left panel's right edge: 52 px on the rail, the panel's width open, 0 on a phone", () => {
  assert.equal(titleBarLeft({ phone: true, rail: false, width: 296 }), 0, "the phone has no panel above the tabs");
  assert.equal(titleBarLeft({ phone: true, rail: true, width: LEFT_RAIL }), 0);
  assert.equal(titleBarLeft({ phone: false, rail: true, width: LEFT_RAIL }), LEFT_RAIL);
  assert.equal(titleBarLeft({ phone: false, rail: false, width: 296 }), 296);
  assert.equal(titleBarLeft({ phone: false, rail: false, width: 420 }), 420, "a resized panel moves the bar with it");
});

test("the panel spans the window's full height: it climbs over the title-bar row instead of leaving an empty one", () => {
  // app.css keeps #app below the fixed bar; the drawer alone takes that row back (the brand row is the panel's own).
  const app = style("App.svelte");
  const drawer = rule(app, ":global(.chrome) .drawer");
  assert.match(drawer, /margin-top: calc\(-1 \* var\(--bar\)\)/, "the drawer starts at the window's top edge");
  assert.match(style("App.svelte"), /\.drawer, \.main, \.panel, \.rrail \{[^}]*border: 1px solid var\(--panel-line\)/, "its edge is the floating panel's");
  // The panel is a flex column of brand row + body; without a height the negative margin would collapse the body.
  assert.match(style("lib/Sidebar.svelte"), /\.brand \{[^}]*height: var\(--title-h\)/);
});

test("the desktop app draws the tabs, +, search and window buttons from the panel's edge, never over it", () => {
  assert.match(markup("App.svelte"), /<bar\.default left=\{titleBarLeft\(/, "App tells the bar where it starts");
  assert.match(style("lib/TitleBar.svelte"), /\.titlebar \{[^}]*left: var\(--left\)/, "the bar is offset by that value");
});

// ── the panel's brand row is the title bar's left end ─────────────────────────────────────────────────────────────

test("the panel's brand row carries the brand in the desktop app and drags the window like the rest of the bar", () => {
  const side = markup("lib/Sidebar.svelte");
  const css = style("lib/Sidebar.svelte");
  assert.doesNotMatch(css, /display: none/, "nothing of the brand row is hidden in the app any more");
  assert.match(side, /<div class="brand" data-tauri-drag-region/, "the row is a drag region");
  assert.match(side, /class="name" data-tauri-drag-region|data-tauri-drag-region[^>]*><span class="name"/, "its text too, so a press on the name drags");
  assert.match(side, /rail-toggle/, "the collapse button keeps its own hit area (never inside the drag region)");
});

// ── the centre is the artboard, not a framed card ────────────────────────────────────────────────────────────────

test("the centre console fills the centre edge to edge: no outer margin, border or radius", () => {
  const app = style("App.svelte");
  assert.doesNotMatch(markup("App.svelte"), /class:card/, "the card class is gone from the centre");
  assert.equal(rule(app, ".viewport.card"), "", "and so is its frame");
  assert.match(rule(app, ".viewport"), /position: relative; flex: 1; min-height: 0;/, "the viewport still fills the column");
});

// ── console tabs on the S4 scale, with the project under the console name ────────────────────────────────────────

test("a console tab reads at 14 px with an 18 px agent icon and the project's name in the mono meta style", () => {
  const css = style("lib/TabStrip.svelte");
  const tab = rule(css, ".tab > button[role=\"tab\"]");
  assert.match(tab, /font-size: 14px/, "the S4 body size, not 12 px");
  assert.match(css, /\.tab :global\(\.agent-ring svg\) \{ width: 18px; height: 18px; \}/, "the agent icon is 18 px");
  const sub = rule(css, ".tab .sub");
  assert.match(sub, /font: var\(--t-meta\)/, "the project sub-label is the mono meta style (12/16 mono)");
  assert.match(markup("lib/TabStrip.svelte"), /<span class="sub label-m">\{space\.name\}<\/span>/, "and it is the project's name, as the artboard's 'console 1 proyect-hydro'");
  assert.match(markup("lib/TabStrip.svelte"), /<span class="t">\{consoleLabel\(c\)\}<\/span>/, "the label is the console's, never the agent's (artboard: 'console 1', not 'Claude')");
  assert.match(css, /\.phone \.tab > button\[role="tab"\] \{[^}]*font-size: 12\.5px/, "the phone keeps its 12.5 px chip");
  assert.match(css, /\.phone \.tab \.sub \{ display: none; \}/, "and draws no project sub-label");
});

// ── the title-bar search keeps its label ─────────────────────────────────────────────────────────────────────────

test("'Ir a un archivo' fits at 1920 and 1440; a narrow 761-999 px strip folds the box into its icon", () => {
  const css = style("lib/TabStrip.svelte");
  const goto = rule(css, ".goto");
  const width = Number(goto.match(/width: ([\d.]+)px/)?.[1] ?? 0);
  assert.ok(width >= 280, `the box is ${width} px wide, enough for the project, the label and the shortcut`);
  assert.match(css, /@container \(max-width: 760px\) \{\s*\.goto \{ width: 28px;/, "it folds on a narrow desktop window");
});

// ── the right review rail's labels ───────────────────────────────────────────────────────────────────────────────

test("the Revisión rail is the floating design's 44 px column of 32 px icon buttons", () => {
  assert.equal(RAIL, 44);
  const rail = style("lib/ReviewPanel.svelte");
  assert.match(rail, /\.rbtn \{[^}]*width: 32px; height: 32px/, "square 32 px buttons in a 44 px rail");
  const panel = markup("lib/ReviewPanel.svelte");
  assert.match(panel, /aria-orientation="vertical"/, "the rail stacks its tabs");
  for (const label of ["Archivos", "Cambios", "Historial", "PRs"]) assert.ok(panel.includes("title={label}") || panel.includes("aria-label={label}"), label);
});

// ── the agent row's two lines ────────────────────────────────────────────────────────────────────────────────────

const con = (id: string, state: AgentState): Console => ({
  id,
  space_id: "s",
  title: id,
  exited: false,
  pid: 1,
  agent: { kind: "pi", label: "Pi", pid: 2, state },
});
const space = (id: string): Space => ({ id, name: id, cwd: `C:\\dev\\${id}`, consoles: [] });
const ref = (project: string, console: string, state: AgentState, text?: string) => ({
  space: space(project),
  console: { ...con(console, state), title: console },
  agent: { kind: "pi", label: "Pi", pid: 2, state, activity: text ? { text, since: "2026-11-25T11:58:00Z" } : null },
});
const NOW = Date.parse("2026-11-25T12:00:00Z");

test("an agent row's second line is never empty: its last activity, else its state in words (Spanish)", () => {
  const rows = agentRows([ref("proyect-hydro", "consola 1", "idle"), ref("web", "api", "working", "Editing App.svelte"), ref("web", "docs", "starting")], NOW, (s) => agentLook(s).label);
  assert.deepEqual(rows.map((r) => r.activity), ["Inactivo", "Editing App.svelte · 2 min", "Iniciando"]);
  assert.deepEqual(rows.map((r) => [r.project, r.console]), [["proyect-hydro", "consola 1"], ["web", "api"], ["web", "docs"]]);
});

test("the agent row's first line is the project alone, without the console suffix (S2)", () => {
  const drawer = style("lib/Drawer.svelte");
  const markupDrawer = markup("lib/Drawer.svelte");
  assert.match(markupDrawer, /<b><span class="proj"><span class="pname">\{row\.project\}<\/span>(?=\{#if hooks)/, "the project keeps its own box");
  assert.doesNotMatch(markupDrawer, /<small>\{row\.console\}<\/small>/, "no console label after the project");
  assert.doesNotMatch(drawer, /\.alist b small/, "and no style for it");
  assert.match(rule(drawer, ".alist b .pname"), /text-overflow: ellipsis/, "a long project name keeps its own ellipsis");
});
