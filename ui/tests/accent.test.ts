// Accent color (odd/tasks/accent-color.md S1-S8): the user picks the app's primary and secondary colors in Ajustes,
// from the screenshot's palette or any color, kept on this device; the working and waiting states follow them and
// Error keeps its fixed red plus a glow.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { ACCENTS, DEFAULT_ACCENT, DEFAULT_SECONDARY, accentName, accentTokens, applyAccent, loadAccent, normalizeAccent, saveAccent } from "../src/lib/accent.ts";

const read = (path: string) => readFileSync(new URL(`../src/${path}`, import.meta.url), "utf8");

function memory(initial: Record<string, string> = {}) {
  const data = new Map(Object.entries(initial));
  return {
    data,
    getItem: (k: string) => data.get(k) ?? null,
    setItem: (k: string, v: string) => void data.set(k, v),
    removeItem: (k: string) => void data.delete(k),
  };
}
const refused = {
  getItem: () => { throw new Error("denied"); },
  setItem: () => { throw new Error("denied"); },
  removeItem: () => { throw new Error("denied"); },
};

function luminance(hex: string): number {
  const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
}
function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

test("S3: the palette is the screenshot's eight colors in its order, and today's blue is the default", () => {
  assert.deepEqual(ACCENTS.map((a) => a.name), ["Verde", "Azul", "Naranja", "Violeta", "Rosa", "Rojo", "Celeste", "Amarillo"]);
  assert.equal(DEFAULT_ACCENT, "#9ecaff");
  assert.equal(ACCENTS.find((a) => a.name === "Azul")?.hex, DEFAULT_ACCENT);
  for (const a of ACCENTS) assert.match(a.hex, /^#[0-9a-f]{6}$/, `${a.name} is a lowercase #rrggbb`);
  assert.equal(new Set(ACCENTS.map((a) => a.hex)).size, ACCENTS.length, "no two swatches are the same color");
});

test("S3/S4: a color is named by its swatch, else it is a free color", () => {
  assert.equal(accentName("#9ECAFF"), "Azul");
  assert.equal(accentName(ACCENTS[0].hex), "Verde");
  assert.equal(accentName("#123456"), "Personalizado");
});

test("S4: only a #rrggbb color is accepted, lowercased", () => {
  assert.equal(normalizeAccent("#A1B2C3"), "#a1b2c3");
  assert.equal(normalizeAccent(" #a1b2c3 "), "#a1b2c3");
  for (const bad of ["", "red", "#abc", "#a1b2c3d4", "a1b2c3", null, undefined, 42]) assert.equal(normalizeAccent(bad), null, String(bad));
});

test("S5: the choice is kept per device; nothing, garbage or a refused storage reads the default", () => {
  assert.equal(loadAccent(memory()), DEFAULT_ACCENT);
  assert.equal(loadAccent(memory({ "hydro.accent": "nope" })), DEFAULT_ACCENT);
  assert.equal(loadAccent(refused), DEFAULT_ACCENT);
  const store = memory();
  saveAccent(store, "#86D993");
  assert.equal(store.data.get("hydro.accent"), "#86d993");
  assert.equal(loadAccent(store), "#86d993");
  saveAccent(store, DEFAULT_ACCENT);
  assert.equal(store.data.has("hydro.accent"), false, "choosing the default forgets the choice");
  saveAccent(store, "not a color");
  assert.equal(store.data.has("hydro.accent"), false, "an invalid color stores nothing");
  assert.doesNotThrow(() => saveAccent(refused, "#86d993"), "a refused localStorage only forgets the choice");
});

test("S1: the default accent derives exactly today's primary tokens", () => {
  assert.deepEqual(accentTokens(DEFAULT_ACCENT), {
    "--primary": "#9ecaff",
    "--on-primary": "#003258",
    "--primary-container": "#00497d",
    "--on-primary-container": "#d1e4ff",
  });
});

test("S1/S3: every swatch derives readable on-* tokens (4.5:1, hydro-design accessibility)", () => {
  for (const a of ACCENTS) {
    const t = accentTokens(a.hex);
    assert.equal(t["--primary"], a.hex);
    for (const v of Object.values(t)) assert.match(v, /^#[0-9a-f]{6}$/, `${a.name}: ${v}`);
    assert.ok(contrast(t["--on-primary"], t["--primary"]) >= 4.5, `${a.name}: on-primary on primary`);
    assert.ok(contrast(t["--on-primary-container"], t["--primary-container"]) >= 4.5, `${a.name}: on-container on container`);
  }
});

test("S4: a dark free color still gets a readable on-primary", () => {
  for (const hex of ["#1a237e", "#000000", "#ffffff", "#ffff00"]) {
    const t = accentTokens(hex);
    assert.ok(contrast(t["--on-primary"], t["--primary"]) >= 4.5, `${hex}: on-primary on primary`);
    assert.ok(contrast(t["--on-primary-container"], t["--primary-container"]) >= 4.5, `${hex}: on-container on container`);
  }
});

test("S1: applying the default clears the overrides; another color sets the four tokens", () => {
  const props = new Map<string, string>();
  const style = { setProperty: (k: string, v: string) => void props.set(k, v), removeProperty: (k: string) => (props.delete(k), "") };
  applyAccent(style, "#86d993");
  assert.deepEqual(Object.fromEntries(props), accentTokens("#86d993"));
  applyAccent(style, DEFAULT_ACCENT);
  assert.equal(props.size, 0, "the default leaves app.css's own values");
});

test("S1/S2: the stored accent is applied before the app mounts, on every client", () => {
  const main = read("main.ts");
  const apply = main.indexOf("applyAccent(document.documentElement.style, loadAccent(localStorage))");
  assert.ok(apply > 0, "main.ts applies the stored accent");
  assert.ok(apply < main.indexOf("mount(App"), "before mounting, so the first paint already has it");
});

test("S6: the working state and the primary tints follow --primary instead of a fixed blue", () => {
  const css = read("app.css");
  const root = css.slice(css.indexOf(":root {"), css.indexOf("}", css.indexOf(":root {")));
  assert.match(root, /--working:\s*var\(--primary\);/);
  assert.match(root, /--row-on:\s*color-mix\(in srgb, var\(--primary\) 14%, transparent\);/);
  assert.match(root, /--sel:\s*color-mix\(in srgb, var\(--primary\) 24%, transparent\);/);
  assert.match(css, /\.chip\.working \{ background: color-mix\(in srgb, var\(--working\) 14%, transparent\);/);
  assert.doesNotMatch(css, /158, 202, 255/, "no fixed copy of the blue is left");
  assert.doesNotMatch(read("lib/Terminal.svelte"), /#9ecaff/i, "the terminal cursor reads --primary");
  assert.doesNotMatch(read("lib/SignIn.svelte"), /#003258/i, "the sign-in logo uses --on-primary");
});

test("S1/S2/S4: Ajustes shows the accent picker on desktop and on the phone, with a free color", () => {
  const settings = read("lib/Settings.svelte");
  assert.match(settings, /import AccentPicker from "\.\/AccentPicker\.svelte"/);
  assert.equal(settings.match(/<AccentPicker/g)?.length, 4, "once per role in the phone page and in desktop General");
  const picker = read("lib/AccentPicker.svelte");
  assert.match(picker, /Color de acento/);
  assert.match(picker, /Color secundario/, "the secondary role has its own title (S7)");
  assert.match(picker, /\{#each ACCENTS as /, "one swatch per palette color");
  assert.match(picker, /type="color"/, "the + opens the native color picker");
  assert.match(picker, /saveAccent\(localStorage, /);
  assert.match(picker, /applyAccent\(document\.documentElement\.style, /);
  assert.match(picker, /dispatchEvent\(new Event\("hydro:accent"\)\)/, "open terminals hear the change");
  assert.match(read("lib/Terminal.svelte"), /addEventListener\("hydro:accent"/);
});

test("S7: the palette's Violeta is the secondary default and derives today's waiting tokens", () => {
  assert.equal(DEFAULT_SECONDARY, "#c9b6ff");
  assert.equal(ACCENTS.find((a) => a.name === "Violeta")?.hex, DEFAULT_SECONDARY);
  assert.equal(accentName("#C9B6FF"), "Violeta");
  assert.deepEqual(accentTokens(DEFAULT_SECONDARY, "secondary"), {
    "--waiting": "#c9b6ff",
    "--on-waiting": "#2a1659",
    "--waiting-container": "#352a5a",
    "--on-waiting-container": "#e9ddff",
  });
});

test("S7: every swatch and free color derives readable secondary tokens (4.5:1)", () => {
  for (const a of ACCENTS) {
    const t = accentTokens(a.hex, "secondary");
    assert.equal(t["--waiting"], a.hex);
    for (const v of Object.values(t)) assert.match(v, /^#[0-9a-f]{6}$/, `${a.name}: ${v}`);
    assert.ok(contrast(t["--on-waiting"], t["--waiting"]) >= 4.5, `${a.name}: on-waiting on waiting`);
    assert.ok(contrast(t["--on-waiting-container"], t["--waiting-container"]) >= 4.5, `${a.name}: on-container on container`);
  }
  for (const hex of ["#1a237e", "#000000", "#ffffff", "#ffff00"]) {
    const t = accentTokens(hex, "secondary");
    assert.ok(contrast(t["--on-waiting"], t["--waiting"]) >= 4.5, `${hex}: on-waiting on waiting`);
    assert.ok(contrast(t["--on-waiting-container"], t["--waiting-container"]) >= 4.5, `${hex}: on-container on container`);
  }
});

test("S7/S5: the secondary is kept per device under its own key; default or garbage forgets it", () => {
  const store = memory({ "hydro.accent2": "#ff8f84", "hydro.accent": "#86d993" });
  assert.equal(loadAccent(store, "secondary"), "#ff8f84");
  assert.equal(loadAccent(store), "#86d993", "each role has its own key");
  assert.equal(loadAccent(memory(), "secondary"), DEFAULT_SECONDARY);
  assert.equal(loadAccent(memory({ "hydro.accent2": "nope" }), "secondary"), DEFAULT_SECONDARY);
  assert.equal(loadAccent(refused, "secondary"), DEFAULT_SECONDARY);
  const s = memory();
  saveAccent(s, "#7FD4EC", "secondary");
  assert.equal(s.data.get("hydro.accent2"), "#7fd4ec");
  assert.equal(s.data.has("hydro.accent"), false, "the primary key stays untouched");
  saveAccent(s, DEFAULT_SECONDARY, "secondary");
  assert.equal(s.data.has("hydro.accent2"), false, "choosing the default forgets the choice");
  saveAccent(s, "not a color", "secondary");
  assert.equal(s.data.has("hydro.accent2"), false, "an invalid color stores nothing");
  assert.doesNotThrow(() => saveAccent(refused, "#7fd4ec", "secondary"), "a refused localStorage only forgets the choice");
});

test("S7: applying the secondary default clears its overrides; another color sets its four tokens", () => {
  const props = new Map<string, string>();
  const style = { setProperty: (k: string, v: string) => void props.set(k, v), removeProperty: (k: string) => (props.delete(k), "") };
  applyAccent(style, "#ff8f84", "secondary");
  assert.deepEqual(Object.fromEntries(props), accentTokens("#ff8f84", "secondary"));
  applyAccent(style, DEFAULT_SECONDARY, "secondary");
  assert.equal(props.size, 0, "the default leaves app.css's own values");
});

test("S7: the waiting tints and the banner follow --waiting, and both roles are applied before mounting", () => {
  const css = read("app.css");
  const root = css.slice(css.indexOf(":root {"), css.indexOf("}", css.indexOf(":root {")));
  assert.match(root, /--waiting-tint:\s*color-mix\(in srgb, var\(--waiting\) 7%, transparent\);/);
  assert.match(root, /--waiting-line:\s*color-mix\(in srgb, var\(--waiting\) 32%, transparent\);/);
  assert.doesNotMatch(css, /201, 182, 255/, "no fixed copy of the violet is left");
  const banner = read("lib/WaitingBanner.svelte");
  assert.match(banner, /color-mix\(in srgb, var\(--waiting\) 12%, transparent\)/, "the gradient tone follows --waiting");
  assert.match(banner, /color-mix\(in srgb, var\(--waiting\) 3%, transparent\)/, "and its far end");
  assert.doesNotMatch(banner, /201, 182, 255/, "no fixed copy of the violet is left");
  const main = read("main.ts");
  const secondary = main.indexOf('applyAccent(document.documentElement.style, loadAccent(localStorage, "secondary"), "secondary")');
  assert.ok(secondary > 0, "main.ts applies the stored secondary accent too");
  assert.ok(secondary < main.indexOf("mount(App"), "before mounting, so the first paint already has it");
});

test("S8: Error keeps its fixed red, gains a glow on dot, ring and chip, and never animates", () => {
  const css = read("app.css").replace(/\/\*[\s\S]*?\*\//g, "");
  for (const sel of [".dot.error", ".agent-ring.error::after", ".chip.error"]) {
    const rule = css.match(new RegExp(`(?:^|\\s)${sel.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")} \\{[^}]*\\}`))?.[0] ?? "";
    assert.match(rule, /box-shadow:[^;]*var\(--error\)/, `${sel} glows in the error colour`);
    assert.doesNotMatch(rule, /animation/, `${sel} never animates`);
  }
  const root = read("app.css");
  assert.match(root, /--error: #ffb4ab;/, "the error colour stays fixed wherever the accent goes");
});
