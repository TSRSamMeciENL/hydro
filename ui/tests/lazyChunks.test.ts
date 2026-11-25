// A lazy chunk that fails to load (offline, or a stale index.html after an update) must say so, never leave a blank
// screen: every first-screen `{#await loadX()}` block in App.svelte needs a `{:catch}` branch (phase 18 T1 verify B1).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");
const FIRST_SCREEN = ["loadDrawer", "loadStatus", "loadTabs", "loadCrumbs", "loadMachines", "loadProjects", "loadProject", "loadReview", "loadBanner"];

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

test("every first-screen lazy block shows an error when its chunk fails to load", () => {
  const blocks = awaitBlocks(src);
  for (const name of FIRST_SCREEN) {
    const found = blocks.get(name);
    assert.ok(found?.length, `${name} has no await block`);
    for (const body of found) assert.match(body, /\{:catch/, `${name} needs a {:catch}: a failed chunk would leave a blank screen`);
  }
});
