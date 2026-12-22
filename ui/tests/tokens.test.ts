import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

// The design tokens live in app.css's :root (hydro-design skill); components and the lazy views read them by name.
const css = readFileSync(new URL("../src/app.css", import.meta.url), "utf8");
const root = css.slice(css.indexOf(":root {"), css.indexOf("}", css.indexOf(":root {")));
const tokens = new Map([...root.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));

test("the compact design's tokens are defined once in :root with the approved values (design/hydro-compact 05-08)", () => {
  const want: Record<string, string> = {
    "--row": "32px",
    "--strip": "36px",
    "--status": "24px",
    "--p-top": "48px",
    "--p-nav": "56px",
    "--p-row": "52px",
    "--p-row-dense": "36px",
    "--p-keys": "44px",
    "--hair": "1px solid var(--outline-variant)",
    "--waiting-tint": "color-mix(in srgb, var(--waiting) 7%, transparent)",
    "--row-on": "color-mix(in srgb, var(--primary) 14%, transparent)",
    "--merged": "#c792ea",
    "--merged-bg": "rgba(199, 146, 234, 0.16)",
    "--closed-bg": "#3a1d26",
    "--diff-fill": "rgba(225, 226, 232, 0.035)",
    "--add-word": "rgba(46, 160, 67, 0.1)",
    "--del-word": "rgba(248, 81, 73, 0.1)",
  };
  for (const [name, value] of Object.entries(want)) assert.equal(tokens.get(name), value, name);
  for (const name of Object.keys(want)) assert.equal(root.split(`${name}:`).length, 2, `${name} is defined once`);
});

test("the editor's tokens are defined once in :root with the values proposed in design/hydro-compact 08", () => {
  const want: Record<string, string> = {
    "--ed-font": "13px",
    "--ed-lh": "20px",
    "--crumb": "26px",
    "--ln-fg": "var(--outline)",
    "--ln-fg-on": "var(--on-surface)",
    "--cur-line": "rgba(225, 226, 232, 0.045)",
    "--guide": "rgba(225, 226, 232, 0.09)",
    "--sel": "color-mix(in srgb, var(--primary) 24%, transparent)",
    "--hit": "rgba(255, 185, 81, 0.18)",
    "--hit-on": "rgba(255, 185, 81, 0.32)",
    "--pop-shadow": "0 4px 12px rgba(0, 0, 0, 0.4)",
  };
  for (const [name, value] of Object.entries(want)) assert.equal(tokens.get(name), value, name);
  for (const name of Object.keys(want)) assert.equal(root.split(`${name}:`).length, 2, `${name} is defined once`);
});

test("the palette and the names untouched views still use stay defined", () => {
  const palette: Record<string, string> = {
    "--primary": "#9ecaff",
    "--surface": "#111418",
    "--surface-low": "#191c20",
    "--surface-high": "#272a2f",
    "--on-surface": "#e1e2e8",
    "--on-surface-variant": "#c3c7cf",
    "--outline": "#8d9199",
    "--outline-variant": "#43474e",
    "--waiting": "#c9b6ff",
    "--waiting-container": "#352a5a",
    "--on-waiting-container": "#e9ddff",
    "--error": "#ffb4ab",
  };
  for (const [name, value] of Object.entries(palette)) assert.equal(tokens.get(name), value, name);
  const legacy = { "--bg": "var(--surface)", "--panel": "var(--surface-low)", "--line": "var(--surface-high)", "--text": "var(--on-surface)", "--muted": "var(--outline)", "--accent": "var(--primary)", "--danger": "var(--error)" };
  for (const [name, value] of Object.entries(legacy)) assert.equal(tokens.get(name), value, name);
});

test("app.css writes no raw hex colour outside :root", () => {
  const rest = css.replace(root, "").replace(/\/\*[\s\S]*?\*\//g, "");
  assert.deepEqual(rest.match(/#[0-9a-f]{3,8}\b/gi) ?? [], []);
});

// The review panel's views and the dialogs restyled in phase 18 T4 read colours by token name. What stays raw:
// black scrims and shadows (no token, reference §1) and the QR code's white quiet zone, which a scanner needs.
const cleaned = ["Files", "Changes", "History", "Pulls", "PrView", "DiffView", "Viewer", "FileEditor", "Devices", "LinkMachine", "NewSpace", "Processes", "MarkdownView"];

test("the review views and dialogs write no raw colour in their styles, only tokens", () => {
  for (const name of cleaned) {
    const src = readFileSync(new URL(`../src/lib/${name}.svelte`, import.meta.url), "utf8");
    const style = (src.match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1].replace(/\/\*[\s\S]*?\*\//g, "");
    const raw = [...(style.match(/#[0-9a-f]{3,8}\b/gi) ?? []), ...(style.match(/rgba?\([^)]*\)/gi) ?? [])];
    const allowed = raw.filter((c) => /^rgba\(0, 0, 0, 0?\.\d+\)$/.test(c) || (name === "Devices" && c === "#fff"));
    assert.deepEqual(raw, allowed, name);
  }
});
