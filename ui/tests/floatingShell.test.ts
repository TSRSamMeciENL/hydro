// The floating desktop shell of odd/tasks/hydro-floating.md T1 (S1-S5, S8, S14): the Hydro palette with the violet
// "needs you", the extra density tokens, rounded panels on a glowing backdrop with an 8 px gutter, 16 px line icons,
// the left drawer's cut text, the branch-only context bar, the right Revisión rail always at the far right, equal
// panel widths and the desktop title bar over the whole window.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DEFAULTS, RAIL, titleBarLeft, LEFT_RAIL } from "../src/lib/panels.ts";

const read = (rel: string) => readFileSync(new URL(rel, import.meta.url), "utf8");
const src = (name: string) => read(`../src/${name}`);
const lib = (name: string) => read(`../src/lib/${name}`);
const css = read("../src/app.css");
const root = css.slice(css.indexOf(":root {"), css.indexOf("}", css.indexOf(":root {")));
const tokens = new Map([...root.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
const style = (file: string) => ((lib(file).match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1]).replace(/\/\*[\s\S]*?\*\//g, "");
const markup = (file: string) => {
  const full = lib(file);
  return full.slice(0, full.indexOf("<style>"));
};

// ── tokens ────────────────────────────────────────────────────────────────────────────────────────────────────────

test("the violet 'needs you', the amber modified file, and the floating shell's own tokens (S1, S5)", () => {
  const want: Record<string, string> = {
    "--waiting": "#c9b6ff",
    "--on-waiting": "#2a1659",
    "--waiting-container": "#352a5a",
    "--on-waiting-container": "#e9ddff",
    "--waiting-tint": "color-mix(in srgb, var(--waiting) 7%, transparent)",
    "--waiting-line": "color-mix(in srgb, var(--waiting) 32%, transparent)",
    "--git-mod": "#e2c08d",
    "--gutter": "8px",
    "--tree-row": "26px",
    "--title-h": "40px",
    "--panel-bg": "rgba(17, 20, 24, 0.78)",
    "--panel-line": "rgba(67, 71, 78, 0.6)",
  };
  for (const [name, value] of Object.entries(want)) assert.equal(tokens.get(name), value, name);
  for (const name of Object.keys(want)) assert.equal(root.split(`${name}:`).length, 2, `${name} is defined once in :root`);
});

test("git modifications read --git-mod, never the waiting colour (S5)", () => {
  assert.match(css, /\.st\.mod \{[^}]*color: var\(--git-mod\)/, "the review views' M keeps the amber git tone");
});

// ── floating panels and backdrop ─────────────────────────────────────────────────────────────────────────────────

const appSrc = read("../src/App.svelte");
const appMarkup = appSrc.slice(0, appSrc.indexOf("<style>"));
const app = ((appSrc.match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1]).replace(/\/\*[\s\S]*?\*\//g, "");

test("the shell is rounded panels with a hairline on a glowing backdrop, separated by the 8 px gutter (S1)", () => {
  const panels = app.match(/\.drawer, \.main, \.panel, \.rrail \{[^}]*\}/)?.[0] ?? "";
  assert.match(panels, /background: var\(--panel-bg\)/, "the panels share the floating surface");
  assert.match(panels, /border: 1px solid var\(--panel-line\)/, "and the thin panel edge");
  assert.match(panels, /border-radius: var\(--r-sm\)/, "and the rounded corners");
  for (const selector of [".drawer", ".main", ".panel", ".rrail"]) {
    assert.ok(app.includes(`${selector} {`) || app.includes(`${selector},`), `${selector} has its own column rule`);
  }
  assert.match(app, /\.shell \{[^}]*padding: 0 var\(--gutter\) var\(--gutter\) var\(--gutter\)/, "the gutter surrounds the panels");
  assert.match(app, /\.drawer \{[^}]*margin-top: var\(--gutter\)/, "the left panel starts 8 px below the top row, as artboard 01 draws it");
  assert.match(app, /radial-gradient\([^)]*var\(--primary-container\)/, "the backdrop glows in Hydro colours");
  assert.match(app, /\.drawer, \.main, \.panel \{ margin-right: var\(--gutter\)/, "each panel leaves the gutter beside it");
});

test("the outer 8 px gutter covers the left and bottom edges and the drawer's top, the title bar after it (S1, S14)", () => {
  assert.match(app, /\.shell \{[^}]*padding: 0 var\(--gutter\) var\(--gutter\) var\(--gutter\)/, "left, right and bottom share the gutter");
  assert.match(app, /\.drawer \{[^}]*margin-top: var\(--gutter\)/, "the open panel starts under the top row");
  assert.match(app, /:global\(\.chrome\) \.drawer \{[^}]*margin-top: calc\(-1 \* var\(--bar\)\)/, "in the app window the panel still reaches the top (S14)");
  assert.match(
    css,
    /\.chrome #app \.titlebar \{[^}]*left: calc\(var\(--left\) \+ var\(--gutter\)\)/,
    "the bar starts at the panel's right edge, one gutter in from the window",
  );
});

// ── 16 px line icons (stroke 1.6) ────────────────────────────────────────────────────────────────────────────────

test("the chrome icons are 16 px line glyphs with a 1.6 stroke, in both sprites (S1)", () => {
  assert.match(lib("Icon.svelte"), /size = 16/);
  assert.doesNotMatch(read("../src/lib/Sprite.svelte").replace(/stroke-width="1\.6"/g, ""), /stroke-width="2"/, "first-load symbols use 1.6");
  assert.doesNotMatch(read("../public/sprite-lazy.svg").replace(/stroke-width="1\.6"/g, ""), /stroke-width="2"/, "lazy symbols use 1.6");
});

// ── left drawer: projects, free space, agents at the bottom (S2, S4) ───────────────────────────────────────────────

// Fork divergence (merge of v0.2.1 into SamDev): upstream's S2 dropped the ±N from the project row; this fork keeps
// it, so the row still says how many files a project has changed. The console suffix stays out, as upstream wants.
test("project rows keep the fork's ±N and agent rows drop the console suffix (S2)", () => {
  const drawer = markup("Drawer.svelte");
  assert.match(drawer, /class="chg"/, "the fork's changed-files count stays in a project row");
  assert.match(drawer, /changedLabel/, "and its helper does too");
  assert.doesNotMatch(drawer, /<small>\{row\.console\}<\/small>/, "no console label after the project");
  assert.doesNotMatch(style("Drawer.svelte"), /\.alist b small/, "no style for that suffix either");
});

test("projects come first, the agents block is pinned to the bottom, Procesos and Ajustes below (S4)", () => {
  const drawer = markup("Drawer.svelte");
  assert.ok(drawer.indexOf('aria-label="Proyectos"') < drawer.indexOf('aria-label="Agentes"'), "projects above agents");
  assert.match(style("Drawer.svelte"), /\.sec\.agents \{[^}]*margin-top: auto/);
  assert.ok(drawer.lastIndexOf("onprocesses") > drawer.indexOf('aria-label="Agentes"'), "the foot follows the agents");
});

// ── console context bar: the branch only (S3) ──────────────────────────────────────────────────────────────────────

test("the wide context bar shows the branch alone, never the changes and PR buttons or the agent (S3)", () => {
  const status = markup("ConsoleStatus.svelte");
  assert.doesNotMatch(status, /class="pill chg"/);
  assert.doesNotMatch(status, /class="pill pr"/);
  assert.doesNotMatch(status, /class="who"/);
  assert.match(status, /class="brseg"/, "the branch stays");
  assert.match(status, /class="modes segmented"/, "the narrow desktop keeps the Vista central selector on its one line");
});

// ── right Revisión rail and equal panels (S1, S8) ─────────────────────────────────────────────────────────────────

test("the Revisión rail is 44 px and always at the far right, the panel opening to its left (S1)", () => {
  assert.equal(RAIL, 44);
  assert.equal(LEFT_RAIL, 52, "the left rail keeps its own width");
  assert.match(appMarkup, /class="rrail"/, "the shell draws the rail");
  assert.match(app, /\.rrail \{[^}]*width: var\(--rail\)/, "the rail is a fixed column");
  assert.match(markup("ReviewPanel.svelte"), /class="rrail"|aria-orientation="vertical"/, "the panel component draws the vertical rail");
});

test("left and right panels share one default width, header height and row density (S8)", () => {
  assert.deepEqual(DEFAULTS, { left: 296, right: 296 });
  assert.equal(tokens.get("--title-h"), "40px");
  assert.match(style("Sidebar.svelte"), /\.brand \{[^}]*height: var\(--brand-h\)/, "the drawer's head is the 44 px panel header (S8), not the 40 px bar");
  assert.match(app, /\.main, \.panel, \.rrail \{[^}]*height: 100%/, "all three columns share the title-bar row");
});

// ── title bar across the window (S14) ─────────────────────────────────────────────────────────────────────────────

test("the title bar is 40 px, starts at the left panel's edge and fills the window when maximized or restored (S14)", () => {
  assert.match(css, /\.chrome \{ --bar: var\(--title-h\); \}/);
  assert.match(style("TitleBar.svelte"), /\.titlebar \{[^}]*left: var\(--left\); right: 0/, "it starts at the panel and reaches the right edge");
  assert.match(style("TitleBar.svelte"), /\.titlebar \{[^}]*height: var\(--bar\)/, "and is --title-h tall");
  assert.equal(titleBarLeft({ phone: false, rail: false, width: 296 }), 296);
});

// ── narrow desktop: search folded to an icon, the mode selector on one line (S1, S8) ─────────────────────────────

test("below 761-999 px the search folds into its icon and the centre selector stays on one line (S8)", () => {
  const tabs = style("TabStrip.svelte");
  assert.match(tabs, /@container \(max-width: 760px\) \{\s*\.goto \{ width: 28px;/, "the search box becomes an icon");
  assert.match(style("ConsoleStatus.svelte"), /\.modes \{[^}]*max-width: 100%/, "the selector never spills");
  assert.match(style("ConsoleStatus.svelte"), /\.modes \{[^}]*overflow-x: auto/, "at 761 px it scrolls instead of clipping 'PRs'");
  assert.match(style("ConsoleStatus.svelte"), /\.modes button \{[^}]*flex: none/, "its segments keep their whole label");
  assert.match(style("ConsoleStatus.svelte"), /\.modes button \{[^}]*white-space: nowrap/, "its buttons stay on one line");
});

// ── phone header, key bar and bottom navigation (S13) ────────────────────────────────────────────────────────────

test("the phone top bar is 44 px with a 15 px title, an 11.5 px subtitle and 34 px buttons (S13)", () => {
  assert.match(app, /\.ptop \{[^}]*min-height: calc\(var\(--p-top-compact\) \+ env\(safe-area-inset-top\)\)/);
  assert.equal(tokens.get("--p-top-compact"), "44px");
  assert.match(app, /\.ptop \.t b \{[^}]*font-size: 15px[^}]*text-overflow: ellipsis[^}]*white-space: nowrap/);
  assert.match(app, /\.ptop \.t > span \{[^}]*font-size: 11\.5px/);
  assert.match(app, /\.ptop \.icon-btn \{[^}]*width: 34px[^}]*height: 34px/);
});

// ── dialogs, sheets, toasts and the waiting banner (S1, S5) ──────────────────────────────────────────────────────

test("dialogs keep the floating edge and the waiting banner becomes a tonal violet shape (S5)", () => {
  assert.match(style("Sheet.svelte"), /border: 1px solid var\(--panel-line\)/);
  assert.match(style("Ask.svelte"), /border: 1px solid var\(--panel-line\)/);
  const banner = style("WaitingBanner.svelte");
  assert.match(banner, /border-bottom: 1px solid var\(--waiting-line\)/, "the strip's own line");
  assert.match(banner, /box-shadow: inset 3px 0 0 var\(--waiting\)/, "the accent bar inside it");
  assert.match(banner, /linear-gradient\(90deg, color-mix\(in srgb, var\(--waiting\) 12%/, "the gradient tone");
  assert.match(banner, /\.banner \.reply \{[^}]*border-radius: var\(--r-full\)/, "the pill Responder");
});
