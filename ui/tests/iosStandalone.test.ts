// The iPhone's home-screen app (odd/tasks/browser-phone.md L15 bugs 1, 2 and 4): the page covers the screen under the
// status bar and the home indicator and pads itself with the safe-area insets, the pairing screen scrolls the field the
// owner types in above the keyboard, and an installed app with no session asks for a code, not for the browser's
// sign-in screen. Svelte files cannot be imported by node (no component tests, ui-coding.md), so the markup and the
// scoped styles are read and pinned here.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
const app = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");
const link = readFileSync(new URL("../src/lib/LinkMachine.svelte", import.meta.url), "utf8");
const hint = readFileSync(new URL("../src/lib/InstallHint.svelte", import.meta.url), "utf8");
const pair = readFileSync(new URL("../src/lib/PhonePair.svelte", import.meta.url), "utf8");
const css = readFileSync(new URL("../src/app.css", import.meta.url), "utf8");

/** A file's scoped `<style>`, comments stripped (a comment may name a value without using it). */
const style = (src: string) => (src.match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1].replace(/\/\*[\s\S]*?\*\//g, "");
/** The declarations of every rule whose selector list names `sel` exactly. */
function decls(src: string, sel: string): string {
  const want = sel.replace(/\s+/g, " ");
  const out: string[] = [];
  for (const m of style(src).matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    if (m[1].split(",").map((s) => s.trim().replace(/\s+/g, " ")).includes(want)) out.push(m[2]);
  }
  return out.join("\n");
}

test("the page covers the whole screen: viewport-fit=cover, which black-translucent needs to hear about the insets", () => {
  const viewport = /<meta name="viewport" content="([^"]+)"/.exec(html)?.[1] ?? "";
  assert.match(viewport, /width=device-width/);
  assert.match(viewport, /initial-scale=1/);
  assert.match(viewport, /viewport-fit=cover/, "without it iOS insets the page and leaves strips around it");
  assert.match(html, /apple-mobile-web-app-status-bar-style" content="black-translucent"/);
});

test("the phone shell fills the screen and pads the four safe areas", () => {
  const shell = decls(app, ".phone");
  assert.match(shell, /height: calc\(var\(--vh, 100dvh\) - var\(--bar, 0px\)\)/, "the keyboard's height, else the window's own");
  assert.match(shell, /padding-left: env\(safe-area-inset-left\)/, "a landscape notch never covers the screens");
  assert.match(shell, /padding-right: env\(safe-area-inset-right\)/);
  assert.match(decls(app, ".ptop"), /env\(safe-area-inset-top\)/, "the top bar clears the status bar");
  assert.match(decls(app, ".pnav"), /env\(safe-area-inset-bottom\)/, "the bottom nav clears the home indicator");
});

test("the installed app with no session pairs with a code of its own (bug 4)", () => {
  assert.match(app, /loadFirstScreen = \(\) => import\("\.\/lib\/PhonePair\.svelte"\)/, "the no-session screen is its own lazy chunk");
  assert.match(app, /\{#await loadFirstScreen\(\) then view\}[\s\S]*?\{:catch e\}/, "and a chunk that fails never leaves a blank screen");
  assert.match(pair, /installedNeedsCode\(\{ standalone: isStandalone\(window\), token: false, app: false \}\)/, "the decision is the tested one in pwa.ts");
  assert.match(pair, /url=\{location\.origin\}/, "the machine is the one already serving the installed app");
  assert.match(pair, /^\s+standalone$/m, "the screen says why a code of its own is needed");
  assert.match(pair, /<SignIn \{onsignin\} \/>/, "its back button falls back to the token form");
  assert.match(decls(pair, ".pair"), /env\(safe-area-inset-left\)/, "the code screen pads the landscape notch like the shell");
  assert.match(decls(pair, ".pair"), /height: calc\(100dvh - var\(--bar, 0px\)\)/, "and is as tall as the window");
});

test("the iPhone install hint says the installed app asks for a code (bug 4)", () => {
  assert.match(hint, /hintNote\("ios"\)/);
});

test("the pairing screen scrolls the field above the keyboard (bug 1)", () => {
  assert.match(link, /onfocusin=\{revealFocused\}/, "every field of the form, when it takes the focus");
  assert.match(link, /revealInScroller\(/, "the form's own box scrolls, so the page never pans under the keyboard");
  assert.match(decls(link, ".body"), /overflow: auto/, "the form is the scroll container");
  assert.match(decls(link, ".body"), /scroll-padding-bottom/, "scrollIntoView keeps the field clear of the keyboard");
});

test("a browser already on that machine types only the code (bug 1)", () => {
  assert.match(link, /sameMachine\(url, location\.origin\)/);
  assert.match(link, /#if onThisMachine/, "the address field gives way to the line that says which machine it is");
  assert.match(link, /Dirección del ordenador/);
  assert.ok(link.indexOf("Dirección del ordenador") > link.indexOf("#if onThisMachine"), "the address is the field it hides");
});

test("the page itself never scrolls on iOS either", () => {
  assert.match(css, /html, body \{ overflow: hidden; overscroll-behavior: none; \}/);
});
