// The icon and shared-component fidelity pass of odd/tasks/hydro-floating-fidelity.md (T11 part A: S1, S5, S8 — shell,
// symbols, shared components). The mockup's `<symbol>` blocks in design/hydro-floating/*.html are the target geometry:
// 24 viewBox, fill none, stroke currentColor at 1.6 with round caps/joins (Icon.svelte's `.ic` rule, app.css), and the
// component recipes the audit lists. The tree/file glyphs live in lazy fileIcons.ts, the rest of the lazy set in
// public/sprite-lazy.svg, and only what the first screen draws stays in Sprite.svelte.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { fileIcon } from "../src/lib/fileIcons.ts";
import { RAIL_ICON } from "../src/lib/panels.ts";

const read = (rel: string) => readFileSync(new URL(rel, import.meta.url), "utf8");
const lib = (name: string) => read(`../src/lib/${name}`);
const css = read("../src/app.css");
const root = css.slice(css.indexOf(":root {"), css.indexOf("}", css.indexOf(":root {")));
const tokens = new Map([...root.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
const style = (file: string) => ((lib(file).match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1]).replace(/\/\*[\s\S]*?\*\//g, "");
const markup = (file: string) => lib(file).slice(0, lib(file).indexOf("<style>"));
const appSrc = read("../src/App.svelte");
const appStyle = ((appSrc.match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1]).replace(/\/\*[\s\S]*?\*\//g, "");
const appMarkup = appSrc.slice(0, appSrc.indexOf("<style>"));

const first = lib("Sprite.svelte");
const lazy = read("../public/sprite-lazy.svg");
const files = lib("fileIcons.ts");

/** The `<symbol>` bodies of one sprite source, by id. */
function symbols(source: string): Map<string, string> {
  const out = new Map<string, string>();
  for (const m of source.matchAll(/<symbol id="([\w-]+)"[^>]*>([\s\S]*?)<\/symbol>/g)) out.set(m[1], m[2]);
  return out;
}
const here = symbols(first);
const there = symbols(lazy);
const tree = symbols(files);
const all = new Map([...here, ...there, ...tree]);
/** One rule of a stylesheet by its exact selector. */
const rule = (sheet: string, selector: string) =>
  sheet.match(new RegExp(`${selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")} \\{[^}]*\\}`))?.[0] ?? "";
/** Those declarations, order-independent. */
function has(sheet: string, selector: string, decls: string[], what = selector) {
  const body = rule(sheet, selector);
  assert.ok(body, `${what} has its own rule`);
  for (const decl of decls) assert.ok(body.includes(decl), `${what} has ${decl}`);
}

// ── geometry: the mockup's own paths ────────────────────────────────────────────────────────────────────────────────

test("every chrome symbol carries the mockup's path data, in the sprite that draws it (S1)", () => {
  const want: [string, string, string][] = [
    // id, where, a distinctive fragment of the mockup path
    ["i-files", "lazy", '<rect x="8" y="8" width="13" height="13" rx="2"/>'],
    ["i-diff", "lazy", '<circle cx="18" cy="18" r="3"/>'],
    ["i-pr", "lazy", 'd="M13 6h3a2 2 0 0 1 2 2v7M6 9v12"'],
    ["i-merge", "lazy", 'd="M6 21V9a9 9 0 0 0 9 9"'],
    ["i-history", "lazy", 'd="M3 12a9 9 0 1 0 3-6.7L3 8"'],
    ["i-tune", "first", 'd="M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6"'],
    ["i-bot", "first", '<rect x="4" y="8" width="16" height="12" rx="2"/>'],
    ["i-monitor", "first", '<rect x="2" y="3" width="20" height="14" rx="2"/>'],
    ["i-phone", "lazy", '<rect x="6" y="2" width="12" height="20" rx="2"/>'],
    ["i-bell", "first", 'd="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"'],
    ["i-terminal", "lazy", 'd="m4 17 6-5-6-5M12 19h8"'],
    ["i-cpu", "lazy", '<rect x="9" y="9" width="6" height="6"/>'],
    ["i-branch", "lazy", 'd="M6 3v12"'],
    ["i-more", "lazy", 'd="M5 12h.01M12 12h.01M19 12h.01" stroke-width="3"'],
    ["i-more-v", "first", 'd="M12 5h.01M12 12h.01M12 19h.01" stroke-width="3"'],
    ["i-clip", "lazy", 'd="m21 11-8.6 8.6a5.7 5.7 0 0 1-8-8L13 3a3.8 3.8 0 0 1 5.4 5.4l-8.6 8.6a1.9 1.9 0 0 1-2.7-2.7L15 6.5"'],
    ["i-comment", "lazy", 'd="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"'],
    ["i-upload", "lazy", 'd="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M17 8l-5-5-5 5M12 3v12"'],
    ["i-split", "lazy", '<rect x="3" y="3" width="18" height="18" rx="2"/>'],
    ["i-keyboard", "first", '<path d="M6 9h.01M10 9h.01M14 9h.01M18 9h.01M7 15h10"/>'],
    ["i-file-plus", "tree", 'd="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"'],
    ["i-folder-plus", "tree", 'd="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.7-.9l-.8-1.2A2 2 0 0 0 7.9 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2Z"'],
    ["i-trash", "tree", 'd="M3 6h18M8 6V4h8v2M19 6l-1 14H6L5 6"'],
    ["i-panel-l", "lazy", '<path d="M9 3v18"/>'],
    ["i-panel-r", "lazy", '<path d="M15 3v18"/>'],
    ["i-refresh", "lazy", 'd="M21 12a9 9 0 1 1-3-6.7L21 8"'],
    ["i-chev-d", "lazy", 'd="m6 9 6 6 6-6"'],
    ["i-chev-r", "lazy", 'd="m9 6 6 6-6 6"'],
    ["i-save", "lazy", 'd="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"'],
    ["i-eye", "lazy", 'd="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12"'],
    ["i-qr", "lazy", '<rect x="3" y="3" width="7" height="7" rx="1"/>'],
    ["i-power", "lazy", 'd="M12 2v10M18.4 6.6a9 9 0 1 1-12.8 0"'],
    ["i-key", "lazy", '<circle cx="7.5" cy="15.5" r="5.5"/>'],
    ["i-wifi", "lazy", 'd="M5 12.6a10 10 0 0 1 14 0M8.5 16a5 5 0 0 1 7 0M2 8.8a15 15 0 0 1 20 0M12 20h.01"'],
    ["i-dl", "lazy", 'd="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M7 10l5 5 5-5M12 15V3"'],
    ["i-clock", "lazy", '<circle cx="12" cy="12" r="9"/>'],
    ["i-commit", "lazy", '<circle cx="12" cy="12" r="3"/>'],
  ];
  const where: Record<string, Map<string, string>> = { first: here, lazy: there, tree };
  for (const [id, at, fragment] of want) {
    const body = where[at].get(id);
    assert.ok(body, `${id} is defined in ${at}`);
    assert.ok(body!.includes(fragment), `${id} draws the mockup geometry: ${fragment}`);
  }
});

test("an old id that something still calls is an alias of its new glyph, never a second shape (S1)", () => {
  // The phone nav asked for i-home/i-agent, the tree for f-folder/f-file: the aliases point at the mockup symbols.
  for (const [id, target] of [["i-home", "i-monitor"], ["i-agent", "i-bot"]]) {
    assert.match(here.get(id) ?? "", new RegExp(`<use href="#${target}"`), `${id} is ${target}`);
  }
  for (const [id, target] of [["f-folder", "i-folder"], ["f-file", "i-file"], ["i-file-add", "i-file-plus"], ["i-folder-add", "i-folder-plus"]]) {
    assert.match(tree.get(id) ?? "", new RegExp(`<use href="#${target}"`), `${id} is ${target}`);
  }
});

test("the two sprites hold no presentation attributes: the 1.6 stroke is Icon.svelte's inherited rule (S1)", () => {
  for (const source of [first, lazy]) {
    // The agent tiles (a-*) keep their coloured square and white mark: they are brand assets, not line glyphs.
    const glyphs = [...source.matchAll(/<symbol id="(i-[\w-]+)"[^>]*>([\s\S]*?)<\/symbol>/g)].map((m) => m[2]).join("");
    assert.doesNotMatch(glyphs, /fill="none"|stroke="currentColor"|stroke-linecap=/, "symbols inherit from .ic");
  }
  assert.match(css, /\.ic \{[^}]*fill: none;[^}]*stroke: currentColor;[^}]*stroke-width: 1\.6;[^}]*stroke-linecap: round;[^}]*stroke-linejoin: round/, ".ic is the mockup's `.i` rule");
  assert.match(lib("Icon.svelte"), /size = 16/);
});

// ── the symbols exist for every caller, and split by who draws them ─────────────────────────────────────────────────

const SRC = fileURLToPath(new URL("../src/", import.meta.url));
function sources(dir = SRC): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const path = join(dir, e.name);
    if (e.isDirectory()) return sources(path);
    return /\.(svelte|ts)$/.test(e.name) ? [path] : [];
  });
}

test("every icon a component names is defined in one of the three sources", () => {
  const used = new Set<string>();
  for (const file of sources()) {
    const text = readFileSync(file, "utf8");
    for (const m of text.matchAll(/(?:name="|"(?:icon|i))(i-[a-z-]+)"/g)) used.add(m[1]);
    for (const m of text.matchAll(/"i-[a-z-]+"/g)) used.add(m[0].slice(1, -1));
  }
  const dynamic = new Set(["i-file", "i-file-code", "i-file-text", "i-file-cog", "i-folder", "i-folder-open"]);
  const missing = [...used].filter((id) => !all.has(id) && !dynamic.has(id));
  assert.deepEqual(missing, [], "an icon name with no symbol draws nothing");
});

test("only what the first screen draws stays in Sprite.svelte (first-load budget)", () => {
  const lazyOnly = ["i-diff", "i-pr", "i-history", "i-files", "i-cpu", "i-terminal", "i-merge", "i-refresh", "i-panel-r", "i-save", "i-qr", "i-wifi", "i-dl"];
  for (const id of lazyOnly) {
    assert.ok(there.has(id), `${id} is in public/sprite-lazy.svg`);
    assert.ok(!here.has(id), `${id} stays out of the first load`);
  }
  assert.equal([...here.keys()].filter((id) => there.has(id)).length, 0, "no id is defined twice");
  assert.equal([...here.keys()].filter((id) => tree.has(id)).length, 0, "nor in fileIcons.ts");
  assert.equal([...there.keys()].filter((id) => tree.has(id)).length, 0, "nor in both lazy sources");
  // The agent tiles and the tree glyphs are lazy-only: they left the first load for the budget.
  for (const id of ["a-pi", "a-claude", "a-codex", "i-folder", "i-file", "i-file-code"]) {
    assert.ok(!here.has(id), `${id} is not in the first-load sprite`);
    assert.ok(there.has(id) || tree.has(id), `${id} is still defined`);
  }
});

// ── Icon sizes ──────────────────────────────────────────────────────────────────────────────────────────────────────

test("Icon accepts the mockup's sizes, from the 12 px tree chevron to the 26 px agent tile", () => {
  const src = lib("Icon.svelte");
  const sizes = (src.match(/size\?:([^=]+)=/) ?? ["", ""])[1];
  for (const size of [12, 13, 14, 15, 16, 17, 18, 20, 24, 26]) assert.match(sizes, new RegExp(`\\b${size}\\b`), `${size} is a size`);
  assert.doesNotMatch(src, /<style>/, "its CSS is the global .ic rule");
});

test("the Revisión rail draws 17 px icons in its 32 px buttons (S1)", () => {
  assert.equal(RAIL_ICON, 17);
  assert.match(style("ReviewPanel.svelte"), /\.rbtn \{[^}]*width: 32px; height: 32px/);
});

// ── fileIcons: the outline tree/tab/breadcrumb set ─────────────────────────────────────────────────────────────────

test("tree, tab and breadcrumb icons are the outline set, chosen by extension and folder", () => {
  const cases: [string, boolean, string][] = [
    ["docs", true, "i-folder"],
    ["ui/src", true, "i-folder"],
    ["main.ts", false, "i-file-code"],
    ["App.svelte", false, "i-file-code"],
    ["api.rs", false, "i-file-code"],
    ["main.go", false, "i-file-code"],
    ["README.md", false, "i-file-text"],
    ["CHANGELOG.md", false, "i-file-text"],
    ["Cargo.toml", false, "i-file-cog"],
    ["package.json", false, "i-file-cog"],
    ["ci.yml", false, "i-file-cog"],
    ["app.css", false, "i-file"],
    ["LICENSE", false, "i-file"],
    ["photo.png", false, "i-file"],
    ["", false, "i-file"],
  ];
  for (const [path, dir, icon] of cases) assert.equal(fileIcon(path, dir), icon, `${path}${dir ? "/" : ""}`);
  assert.equal(fileIcon("API.TS"), "i-file-code", "case does not matter");
  assert.equal(fileIcon("C:\\repo\\ui\\App.svelte"), "i-file-code", "the directory part is ignored");
});

test("the file glyphs are outline paths with the mockup's own shapes, and no coloured badge is left", () => {
  assert.doesNotMatch(files, /fill="#[0-9a-f]{3,8}"/i, "the coloured letter badges are gone");
  assert.match(tree.get("i-file-code") ?? "", /M10 13l-2 2 2 2M14 13l2 2-2 2/);
  assert.match(tree.get("i-file-text") ?? "", /M8 13h8M8 17h5/);
  assert.match(tree.get("i-file-cog") ?? "", /<circle cx="12" cy="15" r="2"\/>/);
  assert.match(tree.get("i-folder") ?? "", /M4 20h16a2 2 0 0 0 2-2V8/);
  assert.match(there.get("i-folder-open") ?? "", /m6 14 1.5-2.9A2 2 0 0 1 9.2 10H20/);
});

// ── app.css: the shared components of the mockup ───────────────────────────────────────────────────────────────────

test("the base text is the mockup's 13/18, and the new surface tokens live once in :root (S1, S8)", () => {
  assert.equal(tokens.get("--t-body"), "13px/18px var(--font)");
  const want: Record<string, string> = {
    "--btn-bg": "rgba(39, 42, 47, 0.5)",
    "--tab-on": "rgba(39, 42, 47, 0.75)",
    "--field-bg": "rgba(11, 14, 18, 0.45)",
    "--search-bg": "rgba(11, 14, 18, 0.35)",
    "--p-nav-h": "64px",
    "--p-nav-bg": "rgba(11, 14, 18, 0.85)",
  };
  for (const [name, value] of Object.entries(want)) {
    assert.equal(tokens.get(name), value, name);
    assert.equal(root.split(`${name}:`).length, 2, `${name} is defined once in :root`);
  }
});

test("buttons, chips, segments, badges, inputs and switches are the mockup's shapes (S1)", () => {
  has(css, ".btn", ["height: 30px", "border-radius: var(--r-sm)", "border: 1px solid var(--panel-line)", "background: var(--btn-bg)", "font-weight: 400"], ".btn");
  has(css, ".btn.filled", ["background: var(--primary)"], "the filled button");
  has(css, ".btn.outlined", ["border: 1px solid var(--panel-line)", "color: var(--on-surface)"], "the neutral outlined button");
  has(css, ".btn.warn", ["background: var(--waiting-container)"], "the waiting button");
  has(css, ".chip", ["height: 20px", "border-radius: var(--r-full)", "font: 600 11px/16px var(--font)"], ".chip");
  has(css, ".chip.idle", ["box-shadow: inset 0 0 0 1px var(--outline-variant)"], "the idle ring");
  has(css, ".nav-item.active", ["background: var(--row-on)"], "the active row");
  has(css, ".segmented", ["padding: 2px", "border: 1px solid var(--panel-line)"], "one pill");
  has(css, ".segmented button", ["height: 24px", "border-radius: 6px"], "the 24 px segments");
  has(css, ".segmented button.on", ["background: var(--surface-high)"], "the selected segment");
  has(css, ".app-badge", ["border-radius: var(--r-full)", "font: 600 10.5px/16px var(--mono)"], "the badge");
  has(css, "input", ["height: 32px", "border: 1px solid var(--panel-line)", "background: var(--field-bg)"], "the input recipe");
  has(css, ".switch", ["width: 34px", "height: 20px", "background: var(--surface-highest)", "border: 0"], "the switch");
  has(css, ".switch::after", ["width: 14px", "height: 14px"], "its knob");
});

// ── App.svelte: the phone shell, the review column and the brand ───────────────────────────────────────────────────

test("the phone nav is the floating 64 px bar: monitor/bot/bell/tune, 11.5 px labels, a 52x28 active pill (S1)", () => {
  assert.match(appMarkup, /\["machines", "Equipos", "i-monitor"\]/);
  assert.match(appMarkup, /\["agents", "Agentes", "i-bot"\]/);
  assert.match(appMarkup, /\["alerts", "Alertas", "i-bell"\]/);
  assert.match(appMarkup, /\["settings", "Ajustes", "i-tune"\]/);
  assert.match(appMarkup, /<Icon name="i-more-v" size=\{20\} \/>/, "the top bar's menu is the three vertical dots at 20 px");
  const nav = appStyle.match(/(?:^|\s)\.pnav \{[^}]*\}/)?.[0] ?? "";
  assert.match(nav, /min-height: calc\(var\(--p-nav-h\) \+ env\(safe-area-inset-bottom\)\)/, "64 px");
  assert.match(nav, /background: var\(--p-nav-bg\)/, "the floating bar's own tone");
  assert.match(appStyle, /\.pnav button \{[^}]*font-size: 11\.5px;[^}]*font-weight: 400;[^}]*color: var\(--outline\)/, "11.5/400 on --outline");
  assert.match(appStyle, /\.pnav \.pill \{[^}]*width: 52px; height: 28px/, "the active pill is 52x28");
  assert.match(appStyle, /\.pnav \.on \.pill \{[^}]*background: var\(--row-on\);[^}]*color: var\(--primary\)/, "on --row-on with a --primary icon");
});

test("the phone screens sit on the glow backdrop, and the review column is a flex column (S1)", () => {
  assert.match(appStyle, /\.phone \{[^}]*radial-gradient\(/, "the phone background glows like the backdrop");
  assert.match(appStyle, /\.panel \{ display: flex; flex-direction: column/, "Files' footer sits at the bottom of the whole panel");
});

test("the brand is an 18 px gradient tile with the mark on it (S1)", () => {
  assert.match(appStyle, /\.logo \{[^}]*width: 18px; height: 18px/, "App's phone header");
  assert.match(style("Sidebar.svelte"), /\.logo \{[^}]*width: 18px; height: 18px/, "the drawer's brand row");
  for (const file of [appStyle, style("Sidebar.svelte")]) assert.match(file, /\.logo \{[^}]*linear-gradient\(135deg, var\(--primary-container\), var\(--on-primary\)\)/);
});

// ── Sidebar and Drawer: the two panels share one header and one list rhythm (S8) ───────────────────────────────────

test("the brand row is the drawer's header: 9 px gap, 14 px left padding and the machine beside the name (S8)", () => {
  const brand = style("Sidebar.svelte").match(/(?:^|\s)\.brand \{[^}]*\}/)?.[0] ?? "";
  assert.match(brand, /gap: 9px/);
  assert.match(brand, /padding: 0 8px 0 14px/);
  assert.match(brand, /height: var\(--brand-h\)/, "the panel head's own height");
  assert.equal(tokens.get("--brand-h"), "44px", "the panel heads are 44 px (S8)");
  assert.equal(tokens.get("--title-h"), "40px", "while the title bar keeps its 40 px (S14)");
});

test("the drawer's section headers, filter, rows and foot follow the mockup (S1, S8)", () => {
  const s = style("Drawer.svelte");
  const head = s.match(/(?:^|\s)\.sechead \{[^}]*\}/)?.[0] ?? "";
  assert.match(head, /height: 28px/, "a 28 px section header");
  assert.match(head, /padding: 0 10px 0 14px/);
  assert.match(s, /\.lbl \{[^}]*font: 600 10\.5px\/16px var\(--font\);[^}]*letter-spacing: 0\.06em/, "10.5 px UI-font caps");
  assert.match(s, /\.n \{[^}]*font-family: var\(--mono\);[^}]*color: var\(--outline\)/, "the count is mono, muted");
  const filter = s.match(/(?:^|\s)\.filter \{[^}]*\}/)?.[0] ?? "";
  assert.match(filter, /height: 30px/, "the 30 px search field");
  assert.match(filter, /border: 1px solid var\(--panel-line\)/);
  assert.match(filter, /background: var\(--search-bg\)/);
  assert.match(markup("Drawer.svelte"), /<kbd>Ctrl K<\/kbd>/, "the field carries its shortcut");
  assert.match(s, /\.br \{[^}]*font: 11px\/16px var\(--mono\)/, "the branch is 11 px mono");
  assert.match(markup("Drawer.svelte"), /class="nav-item [^"]*bfoot|class="btn|btn bfoot/, "the foot draws two bordered buttons");
  assert.match(s, /\.bottom \.btn \{[^}]*height: 32px/, "32 px foot buttons");
});

// ── TabStrip: 30 px pills over a transparent row (S1) ───────────────────────────────────────────────────────────────

test("the tab strip is pills, not bands: 30 px, r8, 13 px, the close button only on hover or the active tab (S1)", () => {
  const s = style("TabStrip.svelte");
  const strip = s.match(/(?:^|\s)\.strip \{[^}]*\}/)?.[0] ?? "";
  assert.match(strip, /background: transparent/, "the row is the panel's own surface");
  has(s, '.tab > button[role="tab"]', ["height: 30px", "border-radius: var(--r-sm)", "font-size: 13px", "color: var(--outline)"], "the mockup pill");
  has(s, ".tab.active", ["background: var(--tab-on)", "box-shadow: inset 0 0 0 1px var(--panel-line)"], "the active pill");
  assert.match(s, /\.tab \.x \{[^}]*opacity: 0/, "the close button waits for hover");
  assert.match(s, /\.tab\.active \.x, \.tab:hover \.x[^{]*\{[^}]*opacity: 1/);
  assert.doesNotMatch(markup("TabStrip.svelte"), /class="sub label-m"/, "no project name after the console's title");
  const goto = s.match(/(?:^|\s)\.goto \{[^}]*\}/)?.[0] ?? "";
  assert.match(goto, /width: 260px; height: 28px/, "the 260x28 search box");
  assert.match(goto, /border-radius: var\(--r-sm\);[^}]*background: var\(--search-bg\);[^}]*font-size: 12\.5px/, "its own field recipe");
});

// ── the waiting banner, menus, sheets and Ajustes ───────────────────────────────────────────────────────────────────

test("the waiting banner is a full-width violet strip with an inset accent bar and a pill answer (S5)", () => {
  const s = style("WaitingBanner.svelte");
  const banner = s.match(/(?:^|\s)\.banner \{[^}]*\}/)?.[0] ?? "";
  assert.match(banner, /padding: 10px 14px/, "the mockup's padding");
  assert.match(banner, /linear-gradient\(90deg, color-mix\(in srgb, var\(--waiting\) 12%, transparent\), color-mix\(in srgb, var\(--waiting\) 3%, transparent\)\)/, "the gradient tone");
  assert.match(banner, /border-bottom: 1px solid var\(--waiting-line\)/);
  assert.match(banner, /box-shadow: inset 3px 0 0 var\(--waiting\)/, "a 3 px accent bar inside the strip");
  assert.match(s, /\.banner \.reply \{[^}]*border-radius: var\(--r-full\)/, "the pill Responder");
});

test("the + menu is the mockup's popover with two 13 px rows and a bot for the agent", () => {
  const s = style("NewMenu.svelte");
  const menu = s.match(/(?:^|\s)\.menu \{[^}]*\}/)?.[0] ?? "";
  assert.match(menu, /background: var\(--surface-container\)/, "the dialog's surface");
  assert.match(menu, /border: 1px solid var\(--panel-line\)/);
  assert.match(menu, /border-radius: var\(--r-md\)/);
  assert.match(menu, /box-shadow: var\(--shadow-dialog\)/);
  assert.match(s, /\[role="menuitem"\] \{[^}]*height: 32px;[^}]*border-radius: var\(--r-sm\);[^}]*font-size: 13px/, "30-32 px rows");
  assert.match(markup("NewMenu.svelte"), /<Icon name="i-bot" size=\{16\} \/>Agente/, "the agent row draws the bot");
});

test("Ajustes is a left navigation column of icon rows, not top tabs (S1)", () => {
  const s = style("Settings.svelte");
  const nav = s.match(/(?:^|\s)\.subtabs \{[^}]*\}/)?.[0] ?? "";
  assert.match(nav, /flex-direction: column/, "the sections stack on the left");
  assert.match(s, /\.subtabs button \{[^}]*justify-content: flex-start/, "each row is icon + label");
  assert.match(s, /\.subtabs button \{[^}]*font-size: 13px/, "13 px rows");
  assert.match(s, /\.subtabs button > :global\(svg\) \{[^}]*width: 15px; height: 15px/, "15 px icons");
  const m = markup("Settings.svelte");
  for (const [label, icon] of [["General", "i-tune"], ["Consolas y agentes", "i-terminal"], ["Equipos y dispositivos", "i-monitor"], ["Actualizaciones", "i-dl"]]) {
    assert.match(m, new RegExp(`<Icon name="${icon}" size=\\{15\\} /><span>${label}<small>`), `${label} draws ${icon} and its subtitle`);
  }
  assert.match(s, /\.subtabs button span small \{[^}]*font-size: 12px;[^}]*color: var\(--outline\)/, "its subtitle is UI-font 12 on --outline");
});

test("a sheet's title row is the dialog's 15/22 heading between 14/12 and 18 px of padding (S1)", () => {
  const s = style("Sheet.svelte");
  const title = s.match(/(?:^|\s)\.title \{[^}]*\}/)?.[0] ?? "";
  assert.match(title, /padding: 14px 12px 12px 18px/, "the mockup's title row");
  assert.match(title, /font: 600 15px\/22px var\(--font\)/);
  assert.match(markup("Sheet.svelte"), /<Icon name="i-close" size=\{18\} \/>/, "an 18 px close icon");
});

// ── the Revisión rail's counts and its own collapse (S1) ────────────────────────────────────────────────────────────

test("the Revisión rail shows its counts and the panel toggle at the bottom (S1)", () => {
  const s = style("ReviewPanel.svelte");
  const m = markup("ReviewPanel.svelte");
  assert.match(m, /class="rbadge/, "a count badge on the Cambios/PRs tabs");
  has(s, ".rbadge.p", ["background: var(--primary)", "color: var(--on-primary)"], "Cambios' badge is the primary one");
  assert.match(m, /<Icon name="i-panel-r" size=\{RAIL_ICON\} \/>/, "the panel toggle at the foot");
  assert.match(s, /\.rrail \.foot \{[^}]*margin-top: auto/, "pushed to the bottom of the rail");
  assert.match(appMarkup, /onrailtoggle=/, "App hands the toggle the panel's state");
});

// ── the English/Spanish and copy rules are untouched: the panel verbs stay Spanish ──────────────────────────────────

test("the new chrome copy is Spanish", () => {
  for (const [file, words] of [["WaitingBanner.svelte", /Responder/], ["Drawer.svelte", /Proyectos/], ["NewMenu.svelte", /Consola/]] as const) {
    assert.match(markup(file as string), words, `${file} keeps its Spanish label`);
  }
});
