// S9 of odd/tasks/hydro-floating.md (artboards 14-15): what a heavy review view shows while it loads. A first load
// waits 150 ms before its skeleton, so a fast answer never flashes it; a reload with data on screen keeps the data and
// shows only the 2 px bar; a failure shows its reason with "Reintentar".
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { SKELETON_DELAY_MS, abortLoad, beginLoad, finishLoad, loadView, newLoad, resetLoad, type LoadState } from "../src/lib/loading.ts";

const style = (file: string) => {
  const src = readFileSync(new URL(`../src/lib/${file}`, import.meta.url), "utf8");
  return (src.match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1];
};

/** A fake clock: the tests decide exactly when the skeleton's delay elapses. */
function clock() {
  let now = 0;
  let id = 0;
  const jobs = new Map<number, { at: number; fn: () => void }>();
  return {
    timers: {
      set(fn: () => void, ms: number) {
        jobs.set(++id, { at: now + ms, fn });
        return id;
      },
      clear(job: number) {
        jobs.delete(job);
      },
    },
    advance(ms: number) {
      now += ms;
      for (const [key, job] of [...jobs]) {
        if (job.at > now) continue;
        jobs.delete(key);
        job.fn();
      }
    },
    pending: () => jobs.size,
  };
}

function firstLoad(): { load: LoadState; c: ReturnType<typeof clock> } {
  const c = clock();
  const load = newLoad();
  beginLoad(load, c.timers);
  return { load, c };
}

test("a first load shows the bar at once and the skeleton only after 150 ms", () => {
  assert.equal(SKELETON_DELAY_MS, 150);
  const { load, c } = firstLoad();
  assert.deepEqual(loadView(load), { skeleton: false, bar: true, reason: null, retry: false }, "no skeleton flash yet");
  c.advance(SKELETON_DELAY_MS - 1);
  assert.equal(loadView(load).skeleton, false, "still under the delay");
  c.advance(1);
  assert.deepEqual(loadView(load), { skeleton: true, bar: true, reason: null, retry: false });
});

test("a load that answers before the delay never flashes the skeleton, and leaves no timer behind", () => {
  const { load, c } = firstLoad();
  c.advance(100);
  finishLoad(load, null, c.timers);
  assert.deepEqual(loadView(load), { skeleton: false, bar: false, reason: null, retry: false });
  assert.equal(c.pending(), 0, "the delay was cancelled");
  c.advance(1000);
  assert.equal(loadView(load).skeleton, false, "a cancelled timer never turns the skeleton on");
});

test("a reload with data on screen keeps the data and shows only the bar, however slow it is", () => {
  const { load, c } = firstLoad();
  finishLoad(load, null, c.timers);
  beginLoad(load, c.timers);
  c.advance(SKELETON_DELAY_MS * 4);
  assert.deepEqual(loadView(load), { skeleton: false, bar: true, reason: null, retry: false }, "no skeleton over data");
  assert.equal(c.pending(), 0, "a reload needs no delay timer");
  finishLoad(load, null, c.timers);
  assert.equal(loadView(load).bar, false);
});

test("a failure shows its reason and offers Reintentar, with neither skeleton nor bar", () => {
  const { load, c } = firstLoad();
  c.advance(SKELETON_DELAY_MS);
  finishLoad(load, "gh no tiene sesión iniciada en este equipo.", c.timers);
  assert.deepEqual(loadView(load), {
    skeleton: false,
    bar: false,
    reason: "gh no tiene sesión iniciada en este equipo.",
    retry: true,
  });
});

test("retrying a failure clears the reason and starts a first load again", () => {
  const { load, c } = firstLoad();
  finishLoad(load, "no se pudo leer el historial", c.timers);
  beginLoad(load, c.timers);
  assert.deepEqual(loadView(load), { skeleton: false, bar: true, reason: null, retry: false }, "a first load that failed is a first load again");
  c.advance(SKELETON_DELAY_MS);
  assert.equal(loadView(load).skeleton, true);
});

test("a failed reload with data on screen keeps no skeleton and offers the reason", () => {
  const { load, c } = firstLoad();
  finishLoad(load, null, c.timers);
  beginLoad(load, c.timers);
  finishLoad(load, "se cayó la red", c.timers);
  assert.deepEqual(loadView(load), { skeleton: false, bar: false, reason: "se cayó la red", retry: true });
});

test("a newer request wins: the stale one's timer is replaced", () => {
  const c = clock();
  const load = newLoad();
  beginLoad(load, c.timers);
  beginLoad(load, c.timers);
  assert.equal(c.pending(), 1, "only the latest delay is armed");
  c.advance(SKELETON_DELAY_MS);
  assert.equal(loadView(load).skeleton, true);
});

test("leaving the view aborts the pending load without inventing data or a reason", () => {
  const { load, c } = firstLoad();
  c.advance(SKELETON_DELAY_MS);
  abortLoad(load, c.timers);
  assert.deepEqual(loadView(load), { skeleton: false, bar: false, reason: null, retry: false });
  assert.equal(c.pending(), 0);
});

test("switching project forgets the loaded state, so the next load is a first load again", () => {
  const c = clock();
  const load = newLoad();
  beginLoad(load, c.timers);
  finishLoad(load, null, c.timers);
  resetLoad(load, c.timers);
  beginLoad(load, c.timers);
  assert.equal(loadView(load).skeleton, false, "nothing is on screen for the new project");
  c.advance(SKELETON_DELAY_MS);
  assert.equal(loadView(load).skeleton, true);
});

// S9's visual contract: the bar is 2 px of --primary under the header, and the shimmer stops for reduced motion.
test("the bar is a 2 px --primary strip and both pieces stop animating with reduced motion", () => {
  const bar = style("LoadBar.svelte");
  assert.match(bar, /height: 2px/, "the bar is 2 px tall");
  assert.match(bar, /background: var\(--primary\)/, "its sweep is --primary");
  assert.match(bar, /prefers-reduced-motion: reduce[\s\S]*animation: none/, "reduced motion stops the sweep");
  const skeleton = style("Skeleton.svelte");
  assert.match(skeleton, /animation: shimmer/, "the skeleton shimmers");
  assert.match(skeleton, /prefers-reduced-motion: reduce[\s\S]*animation: none/, "reduced motion stops the shimmer");
  assert.doesNotMatch(skeleton, /#[0-9a-f]{3,8}\b/i, "the skeleton reads tokens, not raw colours");
  assert.doesNotMatch(bar, /#[0-9a-f]{3,8}\b/i, "the bar reads tokens, not raw colours");
});

// T9 defect B2 (S9): the history panel reset the list and then awaited GET /git/branches before its first load began,
// so it showed "separada (detached)" and "Aún no hay commits." instead of the skeleton. The load starts first, and
// neither text is drawn while that first load is in flight.
const historySrc = () => readFileSync(new URL("../src/lib/History.svelte", import.meta.url), "utf8");

test("the history panel starts its first load before it asks for the branches (B2, S9)", () => {
  const src = historySrc();
  const reset = src.indexOf("resetLoad(busy);");
  const begin = src.indexOf("beginLoad(busy);", reset);
  const branches = src.indexOf("branches = await", reset);
  assert.ok(reset >= 0, "the project reset loads nothing of the previous one");
  assert.ok(begin > reset, "the first load starts right after the reset");
  assert.ok(branches > begin, "and before the branch request, which therefore waits behind it");
});

test("the history panel names a detached HEAD and an empty log only once it knows (B2, S9)", () => {
  const src = historySrc();
  assert.match(
    src,
    /branches === null \? null : \(branches\.current \?\? "separada \(detached\)"\)/,
    "the branch chip says nothing until the branch list answers",
  );
  assert.match(src, /\{#if !view\.bar\}<div class="empty">\{onlyBranch/, "the empty log waits for the load to end");
});
