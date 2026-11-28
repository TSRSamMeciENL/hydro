// S9 of odd/tasks/sidebar-redesign.md: every user-facing string of the UI is Spanish (decisions L10: only Spanish, no
// language switch). T5's verification found two left in English, so this file pins them and guards the visible copy of
// every screen against the same slip. Code, identifiers, comments and the wire values stay English and are not scanned.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const SRC = fileURLToPath(new URL("../src/", import.meta.url));
const read = (file: string) => readFileSync(join(SRC, file), "utf8");

function svelteFiles(dir = SRC): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const path = join(dir, e.name);
    if (e.isDirectory()) return svelteFiles(path);
    return e.name.endsWith(".svelte") ? [path] : [];
  });
}

/** The visible copy of a component: its text nodes and its static labels, without the script and the styles. */
function copy(src: string): string[] {
  let markup = src.replace(/<script[\s\S]*?<\/script>/g, "").replace(/<style[\s\S]*?<\/style>/g, "");
  // Svelte expressions can nest (`{#if a && !b}`), so pull them out from the inside until none is left.
  for (let before = ""; before !== markup; ) {
    before = markup;
    markup = markup.replace(/\{[^{}]*\}/g, " ");
  }
  const text = [...markup.matchAll(/>([^<>]+)</g)].map((m) => m[1]);
  const labels = [...markup.matchAll(/(?:title|aria-label|placeholder|alt)="([^"]*)"/g)].map((m) => m[1]);
  return [...text, ...labels].map((s) => s.replace(/\s+/g, " ").trim()).filter((s) => s && !/[{}<>]/.test(s));
}

// Words that cannot appear in Spanish copy: an English word the UI shows, and the English function words that give a
// whole English sentence away. Product names, paths and git terms are Spanish copy's own and are left alone.
const ENGLISH =
  /(?<![\p{L}\p{N}_])(Name|Save|Cancel|Close|Open|Loading|Search|Delete|Settings|Copy|Copied|Rename|Remove|Reload|Retry|Refresh|Default|Filter|Done|Clear|Back|Next|Create|Edit|Error|Changes|History|Agent|Agents|Project|Projects|Machine|Machines|Device|Devices|Console|Consoles|Add|the|an|and|your|you|with|this|that|from|when|what|have|will|but|are|has|its|it|so|of|to|in|is|or|as|at|be|by|do|if|on|up|we)(?![\p{L}\p{N}_])/u;

test("the New project sheet names its field in Spanish (S9)", () => {
  const src = read("lib/NewSpace.svelte");
  assert.match(src, /<span>Nombre /, "the field's label is 'Nombre'");
  assert.doesNotMatch(src, />Name\b/, "the English label is gone");
});

test("the Settings hooks block is Spanish too (S9)", () => {
  const src = read("lib/Settings.svelte");
  assert.doesNotMatch(src, />Agent hooks</);
  assert.doesNotMatch(src, /If an agent stays/);
  assert.match(src, /Hooks de los agentes/, "its title in Spanish");
});

test("no visible string of any screen is English (S9)", () => {
  const found: string[] = [];
  for (const file of svelteFiles()) {
    for (const line of copy(readFileSync(file, "utf8"))) {
      if (ENGLISH.test(line)) found.push(`${file.slice(SRC.length)}: ${line}`);
    }
  }
  assert.deepEqual(found, [], "English copy left in the UI");
});

test("the commit header counts archivos, not files (S9)", () => {
  const src = readFileSync(new URL("../src/lib/History.svelte", import.meta.url), "utf8");
  assert.doesNotMatch(src, /\} file\{/);
  assert.match(src, /\} archivo\{detail\.diff\.files\.length === 1 \? "" : "s"\}/);
});
