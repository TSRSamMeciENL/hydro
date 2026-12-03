// The sprite split is a budget decision (hydro-design rule 6): a symbol only lazily loaded views draw lives in
// public/sprite-lazy.svg, which App fetches on mount, so it never costs first-load bytes. T10 (sidebar-redesign S11) moved
// the review-tab icons and the machine/console icons there to pay for the centre's commit tab.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (rel: string) => readFileSync(new URL(rel, import.meta.url), "utf8");
const firstLoad = read("../src/lib/Sprite.svelte");
const lazy = read("../public/sprite-lazy.svg");
const app = read("../src/App.svelte");
const ids = (svg: string) => new Set([...svg.matchAll(/id="(i-[a-z-]+)"/g)].map((m) => m[1]));

/** The symbols no first-screen component draws: the review tabs (a lazy strip and panel), the machine and console kinds. */
const LAZY_ONLY = ["i-diff", "i-pr", "i-history", "i-files", "i-cpu", "i-terminal"];

test("symbols only lazy views draw stay out of the first load and come from the fetched sprite", () => {
  const here = ids(firstLoad);
  const there = ids(lazy);
  for (const id of LAZY_ONLY) {
    assert.ok(there.has(id), `${id} is in public/sprite-lazy.svg`);
    assert.ok(!here.has(id), `${id} is not in the first-load Sprite.svelte`);
  }
  assert.match(app, /fetch\("sprite-lazy\.svg"\)/, "App fetches that file on mount, so the lazy views' icons resolve");
});

test("the first screen's own symbols stay in Sprite.svelte", () => {
  const here = ids(firstLoad);
  for (const id of ["i-add", "i-close", "i-back", "i-chev", "i-home", "i-agent", "i-tune", "i-hydro"]) {
    assert.ok(here.has(id), `${id} is drawn before any lazy chunk loads`);
  }
  const there = ids(lazy);
  assert.equal([...here].filter((id) => there.has(id)).length, 0, "no symbol is defined twice");
});
