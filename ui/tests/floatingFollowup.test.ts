// The T11 follow-up pass (odd/tasks/hydro-floating.md T11 + S11, artboards 01, 02, 05, 06, 08, 17): the phone's
// download card state, "Descargar" in a file's phone actions, the drawer order and agent block, the plain machine name,
// flat agent tiles, the centre's diff-only Changes tab, the collapsed rail, the editor's header row, the narrow status
// line, the phone's stacked tabs, the Revisión counts and the root file's "./". Source-shape assertions only: node
// cannot mount Svelte components (references/ui-code.md), so these read the components' markup and scoped styles.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), "utf8");
const markup = (f: string) => {
  const full = src(f);
  return full.slice(0, full.indexOf("<style>"));
};
const style = (f: string) => (src(f).match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1].replace(/\/\*[\s\S]*?\*\//g, "");
const rule = (css: string, sel: string) => new RegExp(`(?:^|\\s)${sel.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")} \\{[^}]*\\}`).exec(css)?.[0] ?? "";

// ── the S11 blocker: a phone download's state ─────────────────────────────────────────────────────────────────────

const files = src("lib/Files.svelte");
const filesMarkup = markup("lib/Files.svelte");

test("the download card is fed immutable readings, never compared with Svelte's $state proxy (S11 blocker)", () => {
  for (const name of ["newTransfer", "withProgress", "finishTransfer", "failTransfer"]) assert.match(files, new RegExp("import \\{[^}]*" + name), `the flow uses ${name}`);
  assert.doesNotMatch(files, /transfer !== card/, "the proxy identity comparison is gone");
  assert.match(files, /transfer = withProgress\(transfer, id,/, "progress is applied by the download's id");
  assert.match(files, /transfer = finishTransfer\(transfer, id,/, "so is the done state");
});

test("a file's phone actions offer Descargar, and the download closes the sheet it started from (S11, artboard 17)", () => {
  const sheet = filesMarkup.slice(filesMarkup.indexOf("{#if actions}"), filesMarkup.indexOf("{#if menu}"));
  assert.match(sheet, /!entry\.dir/, "only a file, never a folder, can be downloaded");
  assert.match(sheet, />Descargar</, "artboard 17 screen 1's first action");
  assert.match(sheet, /onclick=\{\(e\) => download\(e, entry\.path\)\}/, "it starts the same streamed download");
  assert.match(files, /sheet = false;\s*actions = null;/, "the card never overlaps an open sheet");
});

test("the banner renders the separator before the project and says Responder everywhere (items 1 and 6)", () => {
  const banner = src("lib/WaitingBanner.svelte");
  assert.match(banner, /.rest {[^}]*margin-left: 0.3em/, "a flex item trims its leading space, so the gap before the separator is a margin");
  assert.match(banner, />Responder</, "the primary button");
  assert.doesNotMatch(banner, />Abrir</, "never Abrir");
});

// ── artboard 01: drawer, brand row and agent tiles ───────────────────────────────────────────────────────────────

const drawer = src("lib/Drawer.svelte");
const drawerMarkup = markup("lib/Drawer.svelte");
const drawerStyle = style("lib/Drawer.svelte");

test("the drawer's search field comes first, then the PROYECTOS header (artboard 01)", () => {
  assert.ok(drawerMarkup.indexOf('class="filter"') < drawerMarkup.indexOf('class="sechead"'), "the field is above the section header");
});

test("the agents block is sized to its content and anchored at the bottom, leaving no gap under the agents (S4)", () => {
  const agents = rule(drawerStyle, ".sec.agents");
  assert.doesNotMatch(agents, /min-height: 40%/, "the old 40 % floor is gone");
  assert.match(agents, /margin-top: auto/, "anchored above Procesos/Ajustes");
  assert.match(rule(drawerStyle, ".sec.projects"), /flex: 1 1 auto/, "the projects take the remaining space");
});

test("an agent row draws no grey dot after the project name (S2, item 4)", () => {
  assert.doesNotMatch(drawerMarkup, /class="nh"/, "no silent-hooks dot in the row");
  assert.doesNotMatch(drawerStyle, /\.alist b \.nh/, "and no rule for it");
});

test("drawer rows and tab icons use the flat agent tile: no state ring, the chip carries the state (item 4)", () => {
  assert.match(src("lib/AgentIcon.svelte"), /flat = false/, "AgentIcon takes the flat tile");
  assert.match(drawerMarkup, /<AgentIcon[^>]*flat/, "the drawer row is flat");
  const tabs = markup("lib/TabStrip.svelte");
  assert.match(tabs, /<AgentIcon[^>]*flat/, "the tab icons are flat");
});

test("the machine name is plain: a dot and an 11.5 px mono name, chevron only on hover or focus (item 3)", () => {
  const host = rule(style("lib/Sidebar.svelte"), ".host");
  assert.match(host, /border: 0/, "no pill border");
  assert.match(host, /background: transparent/, "no pill fill");
  assert.match(host, /font: 11\.5px\/16px var\(--mono\)/, "the artboard's mono name");
  const css = style("lib/Sidebar.svelte");
  assert.match(rule(css, ".host .i"), /opacity: 0/, "the chevron waits");
  assert.match(css, /\.host:hover \.i[^{]*\{[^}]*opacity: 1/, "and shows on hover or focus");
});

// ── artboard 05: the collapsed rail and the editor header ────────────────────────────────────────────────────────

const rail = markup("lib/SidebarRail.svelte");
const railStyle = style("lib/SidebarRail.svelte");

test("the rail has the logo at the top, tone project tiles and the + after the projects (artboard 05)", () => {
  assert.match(src("lib/Sidebar.svelte"), /<Icon name="i-hydro"[^>]*\/>\s*<\/button>/, "the logo is the rail's expand button");
  assert.match(rail, /class="av \{tone\(space\.name\)\}"/, "the drawer's coloured capital-letter tile");
  assert.match(rail, /<span class="av[^>]*>\{space\.name\.slice\(0, 1\)\.toUpperCase\(\)\}/, "one capital letter");
  assert.match(rail, /Abrir proyecto/, "a + after the projects");
  assert.match(rail, /oncreate/, "and it opens the project dialog");
  assert.match(railStyle, /\.av\.t-a \{[^}]*var\(--primary-container\)/, "the drawer's five tones");
  assert.match(railStyle, /\.av\.t-c \{[^}]*var\(--done-container\)/);
});

test("the editor's search, Markdown and save actions sit on the file header row, not under the breadcrumb (artboard 05)", () => {
  const app = markup("App.svelte");
  assert.doesNotMatch(app, /<div class="crumbs">\s*\{#await loadCrumbs\(\)/, "no separate breadcrumb row above the editor");
  assert.match(src("lib/FileTab.svelte"), /header\?/, "the file tab hands the header to the viewer");
  assert.match(src("lib/Viewer.svelte"), /crumbs=\{header \?\? crumbbar\}/, "the editor gets one header row with its actions");
});

// ── artboards 02 and 06 ──────────────────────────────────────────────────────────────────────────────────────────

test("the centre's Cambios tab shows only the diff when the right panel is open on Cambios (item 5)", () => {
  assert.match(src("lib/CenterChanges.svelte"), /onlyDiff/, "the shell tells the centre the panel is open on Cambios");
  const changesMarkup = markup("lib/Changes.svelte");
  assert.match(changesMarkup, /\{#if !onlyDiff\}\s*<div class="list">/, "the second file list is left out");
  assert.match(markup("App.svelte"), /onlyDiff=\{wide && !collapsed && panel === "changes"\}/, "only on a wide desktop with that panel open");
  assert.match(style("lib/Changes.svelte"), /\.changes\.only-diff \{[^}]*grid-template-columns: minmax\(0, 1fr\)/, "the diff takes the whole centre");
  assert.match(changesMarkup, /Abrir en el editor/, "its header offers the editor");
  assert.match(changesMarkup, /Archivo anterior|Anterior/, "and the previous/next file");
});

test("the narrow context bar puts Vista central on the left and the branch on the right (item 7)", () => {
  const css = style("lib/ConsoleStatus.svelte");
  assert.match(markup("lib/ConsoleStatus.svelte"), /class="cs" class:tight class:narrow/, "the bar knows it is narrow");
  assert.match(rule(css, ".cs.narrow .modes"), /order: -1/, "the selector goes first");
  assert.match(rule(css, ".cs.narrow .brseg"), /order: 1/, "the branch last");
});

// ── artboards 08 and 17: the phone ───────────────────────────────────────────────────────────────────────────────

test("phone project sections moved to the app's bottom navigation (request)", () => {
  const css = style("lib/PhoneProject.svelte");
  assert.match(css, /\.pnav \{[^}]*min-height: calc\(var\(--p-nav-h\) \+ env\(safe-area-inset-bottom\)\)/, "the app's 64 px bar and safe area");
  assert.match(css, /\.pnav button \{[^}]*flex-direction: column/, "the glyph sits over the label");
  assert.doesNotMatch(css, /\.ptabs/, "the old top row is gone");
});

test("phone Revisión names its counts and the header says how many files changed (item 10)", () => {
  const m = markup("lib/PhoneProject.svelte");
  assert.match(m, /counts/, "the shell hands the counts over");
  assert.match(m, />Cambios\{#if counts\.changes !== null\}/, "Cambios carries its count");
  assert.match(m, />PRs\{#if counts\.prs !== null\}/, "PRs too");
  assert.match(m, /`Revisión · \$\{reviewCount\}`/, "the subtitle reads Revisión · N cambios");
  assert.match(m, /plural\(counts\.changes, "cambio"\)/, "with its count in Spanish");
  assert.match(src("lib/ConsoleStatus.svelte"), /pr: prs\?\.length \?\? null/, "the PR count is how many are open, not a number");
  assert.match(src("App.svelte"), /prs: reviewContext\?\.pr \?\? null/, "the shell hands that count to the review tabs");
});

test("a changed file at the repository root shows ./ instead of an empty second line (item 10)", () => {
  assert.match(markup("lib/Changes.svelte"), /p\.dir \? p\.dir\.slice\(0, -1\) : "\.\/"/);
});

test("the phone agent row's '· consola N' is the UI font, not mono (item 11)", () => {
  assert.match(rule(style("lib/AgentsList.svelte"), ".l1 .sub"), /font: 400 11\.5px var\(--font\)/);
});
