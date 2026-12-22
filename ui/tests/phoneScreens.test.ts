// The phone screens of the floating redesign (odd/tasks/hydro-floating.md S1, S5, S13, artboards
// design/hydro-floating/08-mobile-flow.html and 17-mobile-download-update.html): compact 44 px headers, floating
// cards with hairline edges, tiles, and the violet "Needs you" card. Svelte files cannot be imported by node (there
// are no component tests, ui-code.md), so these tests read the components' markup and scoped styles and pin the
// values the artboards draw. Colours are always read by token name; the violet itself lives in app.css `:root`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = (name: string) => readFileSync(new URL(`../src/lib/${name}.svelte`, import.meta.url), "utf8");
/** The component's scoped styles, comments stripped (a comment may name a value without using it). */
const style = (name: string) => (src(name).match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1].replace(/\/\*[\s\S]*?\*\//g, "");
/** The declarations of every rule whose selector list names `sel` exactly. */
function decls(name: string, sel: string): string {
  const want = sel.replace(/\s+/g, " ");
  const out: string[] = [];
  for (const m of style(name).matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const selectors = m[1].split(",").map((s) => s.trim().replace(/\s+/g, " "));
    if (selectors.includes(want)) out.push(m[2]);
  }
  return out.join("\n");
}
const has = (css: string, re: RegExp, what: string) => assert.match(css, re, what);

// S13: "en movil haz este header mas compacto en todo el diseño movil porque ocupa mucho espacio" — 44 px bar, a
// 15 px one-line title, an 11.5 px subtitle and 34 px back/menu buttons (artboard 08 `.ptop`).
for (const screen of ["PhoneProject", "LinkMachine"]) {
  test(`${screen}: the phone header is 44 px with a 15 px one-line title (S13)`, () => {
    const bar = decls(screen, ".ptop");
    has(bar, /min-height: calc\(var\(--p-top-compact\)/, "the bar reads the 44 px compact header token");
    has(bar, /align-items:\s*center/, "its parts sit on one line");
    const title = decls(screen, ".ptop .t b");
    has(title, /font-size:\s*15px/, "the title is 15 px");
    has(title, /line-height:\s*19px/, "on 19 px");
    has(title, /white-space:\s*nowrap/, "the title never wraps");
    has(title, /text-overflow:\s*ellipsis/, "a long title truncates");
    has(decls(screen, ".ptop .ps"), /font-size:\s*11\.5px/, "the subtitle is 11.5 px");
    has(decls(screen, ".ptop .icon-btn"), /width:\s*34px/, "the back/menu buttons are 34 px");
    has(decls(screen, ".ptop .icon-btn"), /height:\s*34px/, "the back/menu buttons are 34 px");
  });
}

test("the project screen keeps one 44 px header line and its sections at the bottom (S13, S1)", () => {
  const markup = src("PhoneProject");
  assert.match(markup, /<header class="ptop">/, "the project screen draws its own compact header");
  assert.match(markup, /<span class="ps">/, "the title has a second line for the state and the console");
  has(decls("PhoneProject", ".ptop .ps"), /font-size:\s*11\.5px/, "that second line is 11.5 px");
  assert.match(markup, /<nav class="pnav"/, "the project's sections are its bottom navigation");
  assert.doesNotMatch(markup, /class="chip status waiting"/, "the state reads in the header's second line, not a chip");
});

// The user's phone request (verbatim in ui/tests/phoneNav.test.ts): the project's sections moved back to the bottom as
// the app's `.pnav`, and only the console chips stay above. The Revisión Cambios/PRs switch still sits in the body.
test("the project's sections are the 64 px bottom navigation, not a row of tabs under the header", () => {
  const markup = src("PhoneProject");
  const nav = markup.indexOf('<nav class="pnav"');
  assert.ok(nav > markup.indexOf('<div class="pbody">'), "the navigation follows the body");
  assert.doesNotMatch(markup, /class="ptabs"/, "the old top row is gone");
  const bar = decls("PhoneProject", ".pnav");
  has(bar, /min-height: calc\(var\(--p-nav-h\) \+ env\(safe-area-inset-bottom\)\)/, "64 px plus the safe area");
  has(bar, /background: var\(--p-nav-bg\)/, "the app's translucent phone bar");
  has(decls("PhoneProject", ".pnav button"), /font-size:\s*11\.5px/, "an 11.5 px label");
  has(decls("PhoneProject", ".pnav .pill"), /width:\s*52px; height:\s*28px/, "a 52x28 pill");
  has(decls("PhoneProject", ".pnav .on .pill"), /background:\s*var\(--row-on\)/, "the open one on --row-on");
  has(decls("PhoneProject", ".pnav .on .pill"), /color:\s*var\(--primary\)/, "with a --primary icon");
  assert.match(markup, /class="pill"><Icon name=\{icon\} size=\{20\}/, "20 px icons");
  const seg = markup.indexOf('class="seg"');
  assert.ok(seg > markup.indexOf('<div class="pbody">'), "Cambios/PRs moved into the body");
});

// S5: "para las decisiones en general cambia ese color naranje [...] y mejora las formas" — a violet tonal card: a
// tinted gradient, a hairline violet edge, the question in its own box, and a pill "Responder".
test("the Needs you card is a violet tonal shape with an accent bar and a question box (S5)", () => {
  const card = decls("NeedsYouCard", ".mini");
  has(card, /color-mix\(in srgb, var\(--waiting\) 13%, transparent\)/, "the card is tinted from --waiting");
  has(card, /border:\s*1px solid var\(--waiting-line/, "a thin violet edge");
  has(card, /border-radius:\s*var\(--r-lg\)/, "the large radius, not a plain row");
  const bar = decls("NeedsYouCard", ".mini::before");
  has(bar, /width:\s*3px/, "the accent bar is 3 px");
  has(bar, /background:\s*var\(--waiting\)/, "in the waiting colour");
  has(decls("NeedsYouCard", ".q"), /border-radius:\s*var\(--r-sm\)/, "the question sits in a tonal box");
});

test("the Needs you card offers Ver consola and a pill Responder (S5, artboard 08 screen 1)", () => {
  const markup = src("NeedsYouCard");
  assert.match(markup, />Ver consola</, "the card names the console button");
  assert.match(markup, />Responder</, "and the reply pill");
  has(decls("NeedsYouCard", ".acts button.reply"), /border-radius:\s*var\(--r-full\)/, "Responder is a pill");
  has(decls("NeedsYouCard", ".acts button.reply"), /background:\s*var\(--waiting-container\)/, "on the waiting container");
  has(decls("NeedsYouCard", ".who b"), /color:\s*var\(--on-waiting-container\)/, "the headline is the on-waiting tone");
});

// S1: the phone lists are floating cards (surface + hairline + 12 px radius) under uppercase section labels.
for (const screen of ["PhoneMachines", "PhoneProjects", "AgentsList", "Alerts"]) {
  test(`${screen}: cards float on a hairline edge under an uppercase section label (S1)`, () => {
    const card = decls(screen, ".card");
    has(card, /background:\s*var\(--panel-bg/, "the card surface is the panel token");
    has(card, /border:\s*1px solid var\(--panel-line/, "with a hairline edge");
    has(card, /border-radius:\s*var\(--r-md\)/, "and the card radius");
    const sec = decls(screen, ".sec");
    has(sec, /text-transform:\s*uppercase/, "section labels are uppercase");
    has(sec, /color:\s*var\(--outline\)/, "in the dim label colour");
    assert.match(src(screen), /class="sec"/, "and the screen draws one");
  });
}

test("a machine card names the machine, its detail and its state in words (S1, artboard 08 screen 1)", () => {
  const markup = src("PhoneMachines");
  assert.match(markup, /machineState\(/, "the state comes from machineState");
  assert.match(markup, /\{m\.name\}/, "the machine's name");
  assert.match(markup, /machineDetail\(m\)/, "its OS and address");
  assert.match(markup, /class="dot \{look\.dot\}"/, "and its state dot");
});

test("a project card is a tile, its name and a mono branch/console line (S1, artboard 08 screen 2)", () => {
  const markup = src("PhoneProjects");
  assert.match(markup, /class="ptile/, "each project has its tile");
  assert.match(markup, /projectAvatar\(/, "with the project's initials");
  assert.match(markup, /projectDetail\(/, "and the branch and consoles on the mono line");
  has(decls("PhoneProjects", ".meta"), /font-size:\s*11\.5px/, "the meta line is 11.5 px");
  has(decls("PhoneProjects", ".meta"), /var\(--mono\)/, "in the mono stack");
  for (const [tone, token] of [["t-a", "--primary-container"], ["t-c", "--done-container"], ["t-e", "--closed-bg"]]) {
    has(decls("PhoneProjects", `.${tone}`), new RegExp(`background:\\s*var\\(${token}\\)`), `${tone} reads ${token}`);
  }
  has(decls("PhoneProjects", ".fab"), /background:\s*var\(--primary\)/, "the FAB is the primary pill");
});

test("the projects screen filters with the shared helper (S1, artboard 08 screen 2)", () => {
  const markup = src("PhoneProjects");
  assert.match(markup, /placeholder="Filtrar proyectos"/, "the filter field says what it does, in Spanish");
  assert.match(markup, /matchesProject\(/, "it reuses sidebar.ts matchesProject");
});

test("an agent row is a card: its project and console, its activity and its state chip (S1, artboard 08 screen 5)", () => {
  const markup = src("AgentsList");
  assert.match(markup, /class="card/, "agents are cards on the phone");
  assert.match(markup, /AgentIcon/, "with the agent's icon and ring");
  assert.match(markup, /chip status \{a\.agent\.state\}/, "and its state chip");
  assert.match(markup, /class="l1"/, "the first line names the project and console");
  assert.match(markup, /class="l2"/, "the second its activity");
});

test("an alert card shows the agent, its title, its detail and how long ago (S1, artboard 08 screen 6)", () => {
  const markup = src("Alerts");
  assert.match(markup, /class="card/, "alerts are cards");
  assert.match(markup, /AgentIcon/, "with the agent's icon");
  assert.match(markup, /class="ago"/, "and when it arrived");
  has(decls("Alerts", ".ago"), /var\(--mono\)/, "the time reads in the mono stack");
});

// The screens read colours by token name only: a raw value would be a second palette (hydro-design hard rule 2).
test("the phone screens write no raw colour, only tokens (S1)", () => {
  for (const screen of ["PhoneMachines", "PhoneProjects", "PhoneProject", "AgentsList", "Alerts", "NeedsYouCard", "MachineMenu", "LinkMachine"]) {
    const raw = [...(style(screen).match(/#[0-9a-f]{3,8}\b/gi) ?? []), ...(style(screen).match(/rgba?\([^)]*\)/gi) ?? [])];
    const allowed = raw.filter((c) => /^rgba\(0, 0, 0, 0?\.\d+\)$/.test(c));
    assert.deepEqual(raw, allowed, screen);
  }
});

// T9 advisories on the phone layout: five 34 px project tabs must fit at 360-390 px (the fifth was cut to "Ag…"),
// and the history header's "Solo esta rama frente a" must wrap at 360 px instead of being cut. T11 item 7 keeps the glyph
// beside its label from 390 px and stacks them only below that.
test("the project's bottom navigation keeps five equal cells and drops the old stacked tab row (request)", () => {
  const s = style("PhoneProject");
  assert.doesNotMatch(s, /\.ptabs/, "the old row under the header is gone");
  assert.match(s, /\.pnav \{[^}]*display: grid; grid-auto-flow: column; grid-auto-columns: 1fr;/, "five equal cells");
});

test("the phone's history header lets its 'frente a' label wrap (S9, T9 advisory)", () => {
  assert.match(style("History"), /@media \(max-width: 760px\)[^{]*\{[\s\S]*?\.vs \{[^}]*white-space: normal/, "it wraps instead of clipping");
});

// "en la parte superior donde indica el nombre del proyecto agregar que se vea el nombre de la rama, como utilizo un
// worktree me confundo de en que rama estoy": the project's header shows its branch beside the name, on every tab.
test("PhoneProject: the header shows the project's branch beside its name", () => {
  const markup = src("PhoneProject");
  const header = (markup.match(/<header class="ptop">([\s\S]*?)<\/header>/) ?? ["", ""])[1];
  assert.match(markup, /branch\??: string \| null/, "the screen takes the branch as a prop");
  assert.match(markup, /branchLabel\(branch\)/, "it words it like the projects list (branchLabel)");
  assert.match(header, /class="pbranch"[^>]*title=\{br\.title\}/, "the header carries a branch chip with its title");
  assert.match(header, /<Icon name="i-branch"/, "with the branch glyph");
  assert.match(header, /\{br\.text\}/, "and the branch name");
  const chip = decls("PhoneProject", ".ptop .pbranch");
  has(chip, /text-overflow:\s*ellipsis/, "a long branch truncates");
  has(chip, /white-space:\s*nowrap/, "on one line");
  has(chip, /flex:\s*0 1 auto/, "and shrinks before the project name disappears");
});

test("App: the phone project screen gets its branch and loads it when it opens", () => {
  const app = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");
  assert.match(app, /branch=\{branches\[activeSpace\.id\]\}/, "App passes the open project's branch");
  assert.match(app, /nav\.screen === "project"[\s\S]{0,200}loadBranches\(\[/, "and fetches it on the project screen");
});
