// T11 follow-up: the differences the side-by-side check of 7a7cbf7 still found against artboards 01, 02, 05-08, 11 and
// 12 (odd/tasks/hydro-floating-fidelity.md). Source-shape assertions only: these are look rules, graded by reading the
// component's own style and markup.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
const src = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), "utf8");
const style = (f: string) => (src(f).match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1].replace(/\/\*[\s\S]*?\*\//g, "");
const rule = (css: string, sel: string) => new RegExp(`(?:^|\\s)${sel.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")} \\{[^}]*\\}`).exec(css)?.[0] ?? "";

test("S1 drawer agent rows: 20 px tile, 6 10 6 12, r 4, UI-font second line", () => {
  const d = src("lib/Drawer.svelte");
  assert.match(d, /\.alist \.ag \{[^}]*width: 20px/);
  assert.match(d, /\.alist \.nav-item \{[^}]*padding: 6px 10px 6px 12px/);
  assert.doesNotMatch(d, /\.alist \.act \{[^}]*var\(--t-meta\)/);
});

test("S5 banner dismiss is a ghost 'Descartar' button", () => {
  assert.match(src("lib/WaitingBanner.svelte"), /class="btn ghost[^"]*"[^>]*>Descartar</);
});

test("S1 phone nav icons are 20 px", () => {
  assert.match(src("App.svelte"), /class="pill"><Icon name=\{icon\} size=\{20\}/);
});

test("S1 narrow centre selector uses the pill segmented look", () => {
  assert.doesNotMatch(src("lib/ConsoleStatus.svelte"), /\.modes button \{[^}]*var\(--t-meta\)/);
});

test("S1 settings subtitles use the UI font", () => {
  assert.doesNotMatch(src("lib/Settings.svelte"), /\.setting \.text span \{[^}]*var\(--t-meta\)/);
  assert.doesNotMatch(src("lib/ConsolesSettings.svelte"), /\.hint \{[^}]*var\(--t-meta\)/);
});

// ── items 1-5, beyond the regexes above ──────────────────────────────────────────────────────────────────────────────

test("S1 drawer agent rows: radius 4 and a 400 name over the 12/18 UI-font second line", () => {
  const s = style("lib/Drawer.svelte");
  assert.match(rule(s, ".alist .nav-item"), /border-radius: var\(--r-xs\)/, "the mockup row radius");
  assert.match(rule(s, ".alist b"), /font-weight: 400/, "the name is not bold in the mockup's row");
  assert.match(rule(s, ".alist .act"), /font: 12px\/18px var\(--font\)/, "the second line is UI font 12/18");
});

test("S5 the banner names the project and the console after the violet headline, question second", () => {
  const m = src("lib/WaitingBanner.svelte");
  assert.match(m, /necesita una decisión<\/b>/);
  assert.match(m, /class="rest">[^<]*\{project\}/, "the project rides the headline in normal colour");
  assert.match(m, /<span class="sub">\{detail\}<\/span>/, "a 12 px second line");
  assert.match(m, /b\.agent\.activity\?\.text/, "the agent's own question is that second line");
  assert.doesNotMatch(m, /i-close/, "the × is gone; Descartar replaces it");
});

test("S1 the narrow selector is the app's .segmented pill with 13 px icons", () => {
  const m = src("lib/ConsoleStatus.svelte");
  assert.match(m, /class="modes segmented"/, "it reuses the shared pill");
  for (const icon of ["i-terminal", "i-files", "i-diff", "i-history", "i-pr"]) assert.match(m, new RegExp(icon), `the ${icon} glyph`);
  assert.match(m, /<Icon name=\{MODE_ICONS\[m\.key\]\} size=\{13\} \/>/, "13 px icons");
  const s = style("lib/ConsoleStatus.svelte");
  assert.match(rule(s, ".modes"), /overflow-x: auto/, "the 409a339 scroll stays");
});

test("S1 settings subtitles are 12 px UI font on --outline; the phone labels share one indent", () => {
  const s = style("lib/Settings.svelte");
  assert.match(rule(s, ".setting .text span"), /font: 12px\/16px var\(--font\)/);
  assert.match(rule(s, ".setting .text span"), /color: var\(--outline\)/);
  assert.match(rule(s, ".note"), /font: 12px\/16px var\(--font\)/);
  assert.match(rule(s, ".prow .pl span"), /font: 12px\/16px var\(--font\)/);
  const c = style("lib/ConsolesSettings.svelte");
  assert.match(rule(c, ".row .text span"), /font: 12px\/16px var\(--font\)/);
  assert.match(rule(c, ".hint"), /font: 12px\/16px var\(--font\)/);
  assert.match(rule(c, ".hint"), /color: var\(--outline\)/);
});

test("S1 a dialog can carry its 18 px title glyph, and the mockup's dialogs pass one", () => {
  const sheet = src("lib/Sheet.svelte");
  assert.match(sheet, /icon\?: string/, "an optional icon prop");
  assert.match(sheet, /\{#if icon\}<Icon name=\{icon\} size=\{18\} \/>\{\/if\}/, "drawn at 18 px before the title");
  assert.match(src("App.svelte"), /title="Ajustes" icon="i-tune"/, "Ajustes");
  assert.match(src("App.svelte"), /title="Abrir proyecto" icon="i-folder-add"/, "Abrir proyecto");
  assert.match(src("lib/MachineMenu.svelte"), /<Sheet title=\{m\.name\} dialog icon="i-cpu"/, "Procesos");
  const devices = src("lib/Devices.svelte");
  assert.match(devices, /<div class="dhead">\s*<Icon name="i-phone" size=\{18\} \/>/, "Vincular: the phone glyph");
  const connect = src("lib/ConnectMachine.svelte");
  assert.match(connect, /<Icon name="i-monitor" size=\{18\} \/>/, "Conectar a otro equipo");
});

// ── items 6-7 ────────────────────────────────────────────────────────────────────────────────────────────────────────

test("S1 machine rows use the monitor glyph (a phone glyph for phones), never the old prompt box", () => {
  for (const f of ["lib/MachineSwitcher.svelte", "lib/MachineMenu.svelte", "lib/PhoneMachines.svelte"]) {
    assert.match(src(f), /i-monitor/, `${f}: the monitor glyph`);
    assert.doesNotMatch(src(f), /machineIcon/, `${f}: not the old terminal icon helper`);
  }
  assert.match(src("lib/MachineSwitcher.svelte"), /<Icon name="i-qr" size=\{16\} \/>Vincular un teléfono o PC…/, "the link row shows a QR");
});

test("S1 the phone project tile is one uppercase letter, as artboard 08 draws it", () => {
  assert.match(src("lib/PhoneProjects.svelte"), /projectAvatar\(s\.name\)\.slice\(0, 1\)\.toUpperCase\(\)/);
});

test("S1 phone project tabs keep the glyph beside the label from 390 px, stacking only below", () => {
  const s = style("lib/PhoneProject.svelte");
  assert.doesNotMatch(s, /@media \(max-width: 4\d\dpx\)/, "no 420 px breakpoint any more");
  assert.match(s, /@media \(max-width: 389px\)/, "390 px and up keep the row layout");
  const base = s.slice(0, s.indexOf("@media"));
  assert.doesNotMatch(rule(base, ".ptabs button"), /flex-direction: column/, "side by side on the wider phones");
});

test("S1 the centre's diff runs edge to edge, without the inner bordered card", () => {
  const changes = rule(style("lib/Changes.svelte"), ".body");
  assert.doesNotMatch(changes, /border: var\(--hair\)/, "no card edge around the diff");
  assert.doesNotMatch(changes, /margin: 0 6px 6px/, "no inset either");
  const commit = rule(style("lib/CenterCommit.svelte"), ".diffbody");
  assert.doesNotMatch(commit, /border: var\(--hair\)/);
  assert.doesNotMatch(commit, /margin: 0 6px 6px/);
  assert.doesNotMatch(commit, /border-radius/, "a full-width body has no card radius");
});

test("S1 the folder after a changed file's name reads in the UI font", () => {
  const s = style("lib/Changes.svelte");
  assert.match(rule(s, ".dir"), /font: 12px\/16px var\(--font\)/);
  const phone = s.slice(s.indexOf("@media (max-width: 760px)"));
  assert.match(rule(phone, ".row .dir"), /var\(--font\)/, "and on the phone too");
});
