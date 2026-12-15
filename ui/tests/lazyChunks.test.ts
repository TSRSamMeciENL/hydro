// A lazy chunk that fails to load (offline, or a stale index.html after an update) must say so, never leave a blank
// screen: every first-screen `{#await loadX()}` block in App.svelte needs a `{:catch}` branch (phase 18 T1 verify B1).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");
const FIRST_SCREEN = ["loadSidebar", "loadSheet", "loadStatus", "loadTabs", "loadCrumbs", "loadMachines", "loadProjects", "loadProject", "loadReview", "loadBanner", "loadQuick", "loadPairLink"];

/** The body of each `{#await name() …}` block, nested awaits included, found with a depth count. */
function awaitBlocks(text: string): Map<string, string[]> {
  const out = new Map<string, string[]>();
  const open = /\{#await (\w+)\(/g;
  for (let m = open.exec(text); m; m = open.exec(text)) {
    let depth = 1;
    const tokens = /\{#await |\{\/await\}/g;
    tokens.lastIndex = open.lastIndex;
    for (let t = tokens.exec(text); t; t = tokens.exec(text)) {
      depth += t[0] === "{#await " ? 1 : -1;
      if (depth === 0) {
        out.set(m[1], [...(out.get(m[1]) ?? []), text.slice(m.index, t.index)]);
        break;
      }
    }
  }
  return out;
}

/** First-screen lazy blocks inside the lazy phone screens (phase 18 T6): the project's status line over the key bar. */
const NESTED: [string, string[]][] = [
  ["PhoneProject.svelte", ["loadStatus"]],
  // The console's helpers panel (agent-state-precision S11), loaded from the status line on first use.
  ["ConsoleStatus.svelte", ["loadHelpers"]],
];

test("every first-screen lazy block shows an error when its chunk fails to load", () => {
  check(src, FIRST_SCREEN);
});

test("the phone screens' own first-screen lazy blocks show an error too", () => {
  for (const [file, names] of NESTED) check(readFileSync(new URL(`../src/lib/${file}`, import.meta.url), "utf8"), names, file);
});

// The start notice (updates S6/S7) is lazy too: a failed chunk must not leave an empty corner or a blank line.
test("the update notice's lazy chunk shows an error when it fails to load", () => {
  check(src, ["loadUpdateNotice"]);
});

// The centre's Changes, PR and commit views (sidebar-redesign S3, S11) load on first use; a failed chunk must say so,
// not blank. App asks loadCenterReview for whichever one is open, so its catch covers all three.
test("the centre's Changes, PR and commit views show an error when their chunk fails to load", () => {
  check(src, ["loadCenterReview"]);
});

function check(text: string, names: string[], file = "App.svelte") {
  const blocks = awaitBlocks(text);
  for (const name of names) {
    const found = blocks.get(name);
    assert.ok(found?.length, `${file}: ${name} has no await block`);
    for (const body of found) assert.match(body, /\{:catch/, `${file}: ${name} needs a {:catch}: a failed chunk would leave a blank screen`);
  }
}
