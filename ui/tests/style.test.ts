import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

// The type scale and the overlay recipe of design/hydro-sidebar 03 (S4, S5), mapped onto the tokens of app.css.
const css = readFileSync(new URL("../src/app.css", import.meta.url), "utf8");
const root = css.slice(css.indexOf(":root {"), css.indexOf("}", css.indexOf(":root {")));
const tokens = new Map([...root.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
const src = (name: string) => readFileSync(new URL(`../src/lib/${name}.svelte`, import.meta.url), "utf8");
const style = (name: string) => (src(name).match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1];

test("one type scale for the whole app, and the base text is body (design/hydro-sidebar 03, S4)", () => {
  assert.equal(tokens.get("--t-title"), "600 16px/22px var(--font)");
  assert.equal(tokens.get("--t-body"), "13px/18px var(--font)", "the mockup's base text (hydro-floating 01 body)");
  assert.equal(tokens.get("--t-meta"), "12px/16px var(--mono)");
  assert.equal(tokens.get("--t-label"), "600 11.5px/16px var(--mono)");
  assert.equal(tokens.get("--font"), '"Segoe UI Variable Text", "Segoe UI", Roboto, system-ui, -apple-system, sans-serif', "font C");
  assert.match(css, /color-scheme: dark;\s*font: var\(--t-body\);/, "the page's base text is the body style");
  // The four type classes read the scale instead of their own sizes.
  for (const [cls, token] of [["label-s", "--t-label"], ["label-m", "--t-meta"], ["label-l", "--t-body"], ["title-m", "--t-title"]]) {
    assert.match(css, new RegExp(`\\.${cls} \\{[^}]*font: var\\(${token}\\)`), cls);
  }
});

test("density: 32 px rows and a 36 px strip, with the drawer's compact rows still available (S4)", () => {
  assert.equal(tokens.get("--row"), "32px");
  assert.equal(tokens.get("--strip"), "36px");
  assert.equal(tokens.get("--row-tight"), "22px", "the left drawer's compact row stays for its own redesign");
});

test("one elevation per layer and one scrim (design/hydro-sidebar 03, S5)", () => {
  assert.equal(tokens.get("--shadow-dialog"), "0 8px 24px rgba(0, 0, 0, 0.5)");
  assert.equal(tokens.get("--shadow-pop"), "var(--pop-shadow)");
  assert.equal(tokens.get("--scrim"), "rgba(0, 0, 0, 0.5)");
});

test("the palette did not change with the type scale", () => {
  const palette: Record<string, string> = {
    "--primary": "#9ecaff",
    "--surface": "#111418",
    "--surface-low": "#191c20",
    "--surface-container": "#1d2024",
    "--surface-high": "#272a2f",
    "--surface-highest": "#32353a",
    "--on-surface": "#e1e2e8",
    "--outline": "#8d9199",
    "--waiting": "#c9b6ff",
    "--waiting-container": "#352a5a",
    "--error": "#ffb4ab",
    "--done": "#7ddb9a",
  };
  for (const [name, value] of Object.entries(palette)) assert.equal(tokens.get(name), value, name);
});

// S5's table, one recipe per layer: surface · radius · shadow, and the scrim only for dialogs.
const DIALOGS: Record<string, string[]> = {
  Sheet: ["--surface-container", "--shadow-dialog", "--scrim", "--r-xl"],
  Ask: ["--surface-container", "--shadow-dialog", "--scrim", "--r-md"],
  Devices: ["--surface-container", "--shadow-dialog", "--scrim", "--r-md"],
  ConsoleKind: ["--surface-container", "--shadow-dialog", "--scrim", "--r-md"],
};
const MENUS: Record<string, string[]> = {
  ConsoleMenu: ["--surface-high", "--shadow-pop", "--r-sm"],
  QuickOpen: ["--surface-high", "--shadow-pop", "--r-sm"],
  TabStrip: ["--surface-high", "--shadow-pop", "--r-sm"],
  Files: ["--surface-high", "--shadow-pop", "--r-sm"],
};

test("every dialog sits on the same surface, radius, shadow and scrim", () => {
  for (const [name, want] of Object.entries(DIALOGS)) {
    const s = style(name);
    for (const token of want) assert.ok(s.includes(`var(${token})`), `${name} uses ${token}`);
    assert.match(s, /height: 48px/, `${name} has the 48 px title row`);
  }
});

test("menus and popovers share surface, radius and shadow, with 32 px items", () => {
  for (const [name, want] of Object.entries(MENUS)) {
    const s = style(name);
    for (const token of want) assert.ok(s.includes(`var(${token})`), `${name} uses ${token}`);
    assert.match(s, /height: 32px/, `${name} has 32 px items`);
  }
});

test("floating notices float on --surface-highest, and the waiting banner is inline with no shadow", () => {
  for (const name of ["Toasts", "UpdateNotice"]) {
    const s = style(name);
    for (const token of ["--surface-highest", "--shadow-pop", "--r-sm"]) assert.ok(s.includes(`var(${token})`), `${name} uses ${token}`);
  }
  // The mockup's strip (hydro-floating 01 `.banner`): a gradient tone, the line under it and a 3 px accent bar inset at
  // the left — an inline layer, never a floating card.
  const banner = style("WaitingBanner");
  for (const token of ["--waiting-line", "--waiting"]) assert.ok(banner.includes(`var(${token})`), `WaitingBanner uses ${token}`);
  assert.match(banner, /box-shadow: inset 3px 0 0/, "only the accent bar's inset, no elevation");
});

test("no overlay invents its own scrim or shadow: both come from the tokens", () => {
  for (const name of ["Sheet", "Ask", "ConsoleKind", "ConsoleMenu", "Toasts", "UpdateNotice", "WaitingBanner", "QuickOpen", "Devices"]) {
    const s = style(name).replace(/\/\*[\s\S]*?\*\//g, "");
    assert.doesNotMatch(s, /rgba\(0, 0, 0,/, `${name} hard-codes a black scrim or shadow`);
  }
});

// The right panel and the review views read the scale (S4); the pieces that keep their own size are the editor and the
// diff (code, not prose), the small state chips and the section counters.
const VIEWS = ["Changes", "History", "Files", "Pulls", "PrView", "Processes", "Settings", "Shortcuts", "UpdatesSection", "Viewer", "Devices", "AgentsList", "Alerts"];

test("the review views use the body, meta and label styles instead of the old compact sizes", () => {
  for (const name of VIEWS) {
    const s = style(name);
    assert.doesNotMatch(s, /font-size: 12\.5px/, `${name} still has the compact 12.5 px body`);
    assert.ok(/font: var\(--t-(body|meta|label|title)\)|font-size: 14px|font: var\(--t-body\)/.test(s), `${name} reads the type scale`);
  }
});

test("right-panel lists keep their row height on the density token so 32 px reaches them", () => {
  for (const name of ["History", "PrView"]) {
    assert.match(style(name), /height: var\(--row\)/, `${name} rows follow --row`);
  }
  // hydro-floating S8: the files tree and the changes list match the left drawer's 26 px rows.
  for (const name of ["Changes", "Files"]) {
    assert.match(style(name), /height: var\(--tree-row\)/, `${name} rows follow --tree-row`);
  }
});

// T9 defect B4: at the 296 px default the Changes list measured 306 px inside a 294 px box (the rows added a 6 px
// margin on each side of width: 100 %), so a horizontal scrollbar appeared and the −N column was clipped. The inset
// belongs to the list, and the rows fill what is left.
test("the Changes list fits its panel: the row's inset comes out of its width, so nothing scrolls sideways (B4)", () => {
  const row = style("Changes").match(/(?:^|\s)\.row \{[^}]*\}/)?.[0] ?? "";
  assert.match(row, /margin: 0 6px/, "the row keeps its 6 px inset");
  assert.match(row, /width: calc\(100% - 12px\)/, "which is taken out of its width, never added to 100 %");
});
