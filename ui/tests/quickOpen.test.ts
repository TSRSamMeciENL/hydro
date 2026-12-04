import { test } from "node:test";
import assert from "node:assert/strict";
import { footer, fresh, fuzzyMatch, idleRemote, listings, loadListing, MAX_AGE, MAX_ROWS, mergeFiles, moveIndex, pieces, recentFiles, remoteSearch, search, SEARCH_MIN, SEARCH_WAIT, searchUrl, splitPath, type FileList, type Remote } from "../src/lib/quickOpen.ts";

const order = (files: string[], query: string, recent: string[] = []) => search(files, query, recent).rows.map((r) => r.path);

test("a query matches the file name before the folders: tabs prefers lib/tabs.ts over centerTabs.test.ts", () => {
  const files = ["ui/tests/centerTabs.test.ts", "ui/tests/tabs.test.ts", "ui/src/lib/tabs.ts"];
  assert.deepEqual(order(files, "tabs"), ["ui/src/lib/tabs.ts", "ui/tests/tabs.test.ts", "ui/tests/centerTabs.test.ts"]);
});

test("appsv finds App.svelte, not a path that spells it across folders", () => {
  const files = ["apps/desktop/vite.config.ts", "apps/mobile/src/service.rs", "ui/src/App.svelte"];
  assert.equal(order(files, "appsv")[0], "ui/src/App.svelte");
});

test("consecutive characters score over scattered ones", () => {
  assert.ok(fuzzyMatch("abc", "x/abc.ts")!.score > fuzzyMatch("abc", "x/axbxc.ts")!.score);
});

test("word, camelCase and folder starts score over inner characters", () => {
  assert.ok(fuzzyMatch("fb", "foo_bar.ts")!.score > fuzzyMatch("fb", "fxxb.ts")!.score);
  assert.ok(fuzzyMatch("fb", "fooBar.ts")!.score > fuzzyMatch("fb", "foobar.ts")!.score);
  assert.ok(fuzzyMatch("sl", "src/lib/x.ts")!.score > fuzzyMatch("sl", "seal/x.ts")!.score);
});

test("a match in the file name wins over one in the folders", () => {
  assert.deepEqual(order(["lib/zzz.ts", "src/lib.rs"], "lib"), ["src/lib.rs", "lib/zzz.ts"]);
});

test("a query with a slash matches across folders", () => {
  assert.deepEqual(order(["ui/src/lib/tabs.ts", "ui/tests/tabs.test.ts"], "lib/tabs"), ["ui/src/lib/tabs.ts"]);
});

test("on equal scores the shorter path wins, then the list's order", () => {
  assert.deepEqual(order(["long/dir/a.ts", "x/a.ts"], "a.ts"), ["x/a.ts", "long/dir/a.ts"]);
  assert.deepEqual(order(["b/x.ts", "a/x.ts"], "x"), ["b/x.ts", "a/x.ts"]);
  assert.deepEqual(order(["b/x.ts", "a/x.ts"], "x"), order(["b/x.ts", "a/x.ts"], "x"));
});

test("smart case: lowercase ignores case, an uppercase letter makes the query exact", () => {
  assert.ok(fuzzyMatch("app", "src/App.svelte"));
  assert.ok(fuzzyMatch("app", "src/app.ts"));
  assert.ok(fuzzyMatch("App", "src/App.svelte"));
  assert.equal(fuzzyMatch("App", "src/app.ts"), null);
});

test("no match: null, and an empty result with no rows", () => {
  assert.equal(fuzzyMatch("zz", "ui/src/App.svelte"), null);
  assert.equal(fuzzyMatch("sa", "as"), null);
  assert.deepEqual(search(["a.ts", "b.ts"], "zz", []), { rows: [], matches: 0 });
});

test("the highlight ranges cover the matched characters, merged when consecutive", () => {
  assert.deepEqual(fuzzyMatch("tabs", "ui/src/lib/tabs.ts")!.ranges, [[11, 15]]);
  assert.deepEqual(fuzzyMatch("appsv", "ui/src/App.svelte")!.ranges, [[7, 10], [11, 13]]);
  assert.deepEqual(fuzzyMatch("lib/tabs", "ui/src/lib/tabs.ts")!.ranges, [[7, 15]]);
});

test("a path splits into its name and folder, and each part into marked pieces", () => {
  assert.deepEqual(splitPath("ui/src/App.svelte"), { name: "App.svelte", folder: "ui/src", start: 7 });
  assert.deepEqual(splitPath("README.md"), { name: "README.md", folder: "", start: 0 });
  const ranges = fuzzyMatch("appsv", "ui/src/App.svelte")!.ranges;
  assert.deepEqual(pieces("App.svelte", ranges, 7), [
    { text: "App", hit: true },
    { text: ".", hit: false },
    { text: "sv", hit: true },
    { text: "elte", hit: false },
  ]);
  assert.deepEqual(pieces("ui/src", ranges, 0), [{ text: "ui/src", hit: false }]);
  assert.deepEqual(pieces("ui/src", [[3, 6], [7, 9]], 0), [{ text: "ui/", hit: false }, { text: "src", hit: true }]);
});

test("an empty query lists the open files first, most recent first, then the rest in the list's order", () => {
  const files = ["a.ts", "b.ts", "c.ts", "d.ts"];
  const { rows, matches } = search(files, "  ", ["c.ts", "gone.ts", "a.ts"]);
  assert.deepEqual(rows.map((r) => [r.path, r.recent]), [["c.ts", true], ["gone.ts", true], ["a.ts", true], ["b.ts", false], ["d.ts", false]]);
  assert.equal(matches, 5);
  assert.deepEqual(rows[0].ranges, []);
});

test("the recent files are the centre's tabs: the one on screen, then the others newest first", () => {
  assert.deepEqual(recentFiles({ files: ["a", "b", "c"], file: "b" }), ["b", "c", "a"]);
  assert.deepEqual(recentFiles({ files: ["a", "b", "c"], file: null }), ["c", "b", "a"]);
  assert.deepEqual(recentFiles({ files: [], file: null }), []);
});

test("at most 60 rows are listed; the count says how many matched", () => {
  const files = Array.from({ length: 100 }, (_, i) => `dir/file${i}.ts`);
  assert.equal(MAX_ROWS, 60);
  const empty = search(files, "", []);
  assert.equal(empty.rows.length, 60);
  assert.equal(empty.matches, 100);
  const typed = search(files, "file", []);
  assert.equal(typed.rows.length, 60);
  assert.equal(typed.matches, 100);
  assert.equal(search(files, "file", [], 5).rows.length, 5);
});

test("the cached list is used for 30 s in the same space with the same ignored-files setting", () => {
  const entry = { space: "s1", all: false, at: 1_000, files: ["a.ts"], truncated: false };
  assert.equal(MAX_AGE, 30_000);
  assert.equal(fresh(undefined, "s1", false, 1_000), false);
  assert.equal(fresh(entry, "s1", false, 1_000 + 29_999), true);
  assert.equal(fresh(entry, "s1", false, 1_000 + 30_000), false);
  assert.equal(fresh(entry, "s2", false, 1_001), false);
  assert.equal(fresh(entry, "s1", true, 1_001), false);
});

test("a listing is fetched once and reused while it is fresh, and again for the other ignored-files setting", async () => {
  listings.clear();
  const asked: string[] = [];
  const fetch = async (path: string) => {
    asked.push(path);
    return { files: ["a.ts"], truncated: true };
  };
  const first = await loadListing(fetch, "s1", true);
  assert.deepEqual(asked, ["/spaces/s1/files?all=1"]);
  assert.deepEqual(first, { space: "s1", all: true, at: first.at, files: ["a.ts"], truncated: true });
  assert.equal(await loadListing(fetch, "s1", true), first, "a fresh list is reused, not fetched again");
  assert.equal(asked.length, 1);
  await loadListing(fetch, "s1", false);
  assert.deepEqual(asked, ["/spaces/s1/files?all=1", "/spaces/s1/files"], "ignored files are another list");
  listings.set("s2", { space: "s2", all: true, at: first.at - MAX_AGE, files: [], truncated: false });
  await loadListing(fetch, "s2", true);
  assert.equal(asked.at(-1), "/spaces/s2/files?all=1", "a list older than MAX_AGE is fetched again");
  listings.clear();
});

test("the footer counts the files and says when the daemon cut the list", () => {
  assert.equal(footer(300, false), "300 archivos");
  assert.equal(footer(1, false), "1 archivo");
  assert.equal(footer(20000, true), "20000 archivos, lista truncada en 20000");
});

test("arrows wrap, pages and Home/End stop at the ends", () => {
  assert.equal(moveIndex(0, "ArrowDown", 5), 1);
  assert.equal(moveIndex(4, "ArrowDown", 5), 0);
  assert.equal(moveIndex(0, "ArrowUp", 5), 4);
  assert.equal(moveIndex(2, "PageDown", 30), 12);
  assert.equal(moveIndex(25, "PageDown", 30), 29);
  assert.equal(moveIndex(5, "PageUp", 30), 0);
  assert.equal(moveIndex(7, "Home", 30), 0);
  assert.equal(moveIndex(7, "End", 30), 29);
  assert.equal(moveIndex(0, "ArrowDown", 0), null);
  assert.equal(moveIndex(0, "a", 5), null);
});

// The daemon's name search (`GET /spaces/{id}/files?q=`) that finds the files the capped listing left out.

/** A `remoteSearch` whose debounce and requests the test drives itself. */
function harness() {
  const states: Remote[] = [];
  const waits: { run: () => void; cancelled: boolean }[] = [];
  const asked: string[] = [];
  const pending: ((r: FileList) => void)[] = [];
  const failed: ((e: unknown) => void)[] = [];
  const ctl = remoteSearch({
    ask: (text) => {
      asked.push(text);
      return new Promise((ok, no) => {
        pending.push(ok);
        failed.push(no);
      });
    },
    onchange: (r) => states.push(r),
    wait: (run) => {
      const w = { run, cancelled: false };
      waits.push(w);
      return () => (w.cancelled = true);
    },
  });
  const settle = () => new Promise((r) => setTimeout(r, 0));
  return { ctl, states, waits, asked, pending, failed, settle };
}

test("the name search waits for typing to pause, asks once, and keeps the ignored marks", async () => {
  assert.equal(SEARCH_MIN, 2);
  assert.equal(SEARCH_WAIT, 150);
  const h = harness();
  h.ctl.update("lar");
  assert.deepEqual(h.states.at(-1), { ...idleRemote(), q: "lar", loading: true }, "the answer is pending, nothing asked yet");
  assert.deepEqual(h.asked, []);
  h.waits[0].run();
  assert.deepEqual(h.asked, ["lar"]);
  h.pending[0]({ files: ["storage/logs/laravel.log"], ignored: ["storage/logs/laravel.log"], truncated: true });
  await h.settle();
  const r = h.states.at(-1)!;
  assert.equal(r.loading, false);
  assert.equal(r.q, "lar");
  assert.deepEqual(r.files, ["storage/logs/laravel.log"]);
  assert.deepEqual([...r.ignored], ["storage/logs/laravel.log"], "the client marks an ignored match as the tree does");
  assert.equal(r.truncated, true);
  assert.equal(r.error, null);
});

test("one letter asks nothing: the local listing answers it", () => {
  const h = harness();
  h.ctl.update(" a ");
  assert.deepEqual(h.waits, [], "no request is scheduled");
  assert.deepEqual(h.asked, []);
  assert.deepEqual(h.states.at(-1), idleRemote(), "the daemon's last answer is dropped");
});

test("typing again cancels the wait, and a slow earlier answer never lands on later text", async () => {
  const h = harness();
  h.ctl.update("web");
  assert.equal(h.waits[0].cancelled, false);
  h.ctl.update("web.php");
  assert.equal(h.waits[0].cancelled, true, "the pending wait is cancelled");
  h.waits[1].run();
  assert.deepEqual(h.asked, ["web.php"], "only the newest text is asked");
  h.ctl.update("laravel");
  h.waits[2].run();
  assert.deepEqual(h.asked, ["web.php", "laravel"]);
  // The newest answer first, then the older one: the older is stale and must not replace it.
  h.pending[1]({ files: ["storage/logs/laravel.log"] });
  await h.settle();
  h.pending[0]({ files: ["routes/web.php"] });
  await h.settle();
  assert.deepEqual(h.states.at(-1)!.files, ["storage/logs/laravel.log"], "the stale answer was dropped");
  assert.ok(!h.states.slice(-1).some((r) => r.files.includes("routes/web.php")));
});

test("a failed name search says why, and keeps nothing", async () => {
  const h = harness();
  h.ctl.update("laravel");
  h.waits[0].run();
  h.failed[0](new Error("No se puede llegar a hydrod: red caída"));
  await h.settle();
  const r = h.states.at(-1)!;
  assert.equal(r.loading, false);
  assert.deepEqual(r.files, []);
  assert.deepEqual((r.error as Error).message, "No se puede llegar a hydrod: red caída");
});

test("stop drops a wait and an answer still on its way", async () => {
  const h = harness();
  h.ctl.update("web");
  assert.equal(h.waits[0].cancelled, false);
  h.waits[0].run();
  assert.deepEqual(h.asked, ["web"]);
  h.ctl.stop();
  h.pending[0]({ files: ["routes/web.php"] });
  await h.settle();
  assert.deepEqual(h.states.at(-1)!.files, [], "the answer of a stopped search is dropped");
});

test("the listing plus the daemon's matches is one file list, each path once", () => {
  assert.deepEqual(mergeFiles(["a.ts"], []), ["a.ts"]);
  assert.deepEqual(mergeFiles(["a.ts"], ["a.ts"]), ["a.ts"], "a file the listing already holds is not added twice");
  assert.deepEqual(mergeFiles(["routes/web.php"], ["storage/logs/laravel.log"]), ["routes/web.php", "storage/logs/laravel.log"]);
  // With the merged list the local filter finds the ignored log the capped listing never held.
  const merged = mergeFiles(["routes/web.php"], ["storage/logs/laravel.log"]);
  assert.deepEqual(search(merged, "laravel.log", []).rows.map((r) => r.path), ["storage/logs/laravel.log"]);
});

test("the name search asks the same route as the listing, under the same ignored-files switch", () => {
  assert.equal(searchUrl("s1", "laravel.log", false), "/spaces/s1/files?q=laravel.log");
  assert.equal(searchUrl("s1", "laravel.log", true), "/spaces/s1/files?q=laravel.log&all=1");
  assert.equal(searchUrl("s1", "a b&c.log", false), "/spaces/s1/files?q=a%20b%26c.log");
});
