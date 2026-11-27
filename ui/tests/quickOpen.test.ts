import { test } from "node:test";
import assert from "node:assert/strict";
import { footer, focusKind, fresh, fuzzyMatch, listings, loadListing, MAX_AGE, MAX_ROWS, moveIndex, opensQuickOpen, pieces, recentFiles, search, splitPath } from "../src/lib/quickOpen.ts";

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
  assert.equal(footer(300, false), "300 files");
  assert.equal(footer(1, false), "1 file");
  assert.equal(footer(20000, true), "20000 files, list truncated at 20000");
});

test("Ctrl+P opens quick open outside a console; in a console only Ctrl+Shift+P or Cmd+P do", () => {
  const key = (k: string, mods: Partial<Record<"ctrlKey" | "metaKey" | "altKey" | "shiftKey", boolean>>) => ({ key: k, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods });
  assert.equal(opensQuickOpen(key("p", { ctrlKey: true }), "other"), true);
  assert.equal(opensQuickOpen(key("P", { ctrlKey: true }), "other"), true);
  assert.equal(opensQuickOpen(key("p", { metaKey: true }), "other"), true);
  assert.equal(opensQuickOpen(key("p", { ctrlKey: true }), "console"), false);
  assert.equal(opensQuickOpen(key("P", { ctrlKey: true, shiftKey: true }), "console"), true);
  assert.equal(opensQuickOpen(key("P", { ctrlKey: true, shiftKey: true }), "other"), true);
  assert.equal(opensQuickOpen(key("p", { metaKey: true }), "console"), true);
  assert.equal(opensQuickOpen(key("p", { ctrlKey: true, altKey: true }), "other"), false);
  assert.equal(opensQuickOpen(key("o", { ctrlKey: true }), "other"), false);
  assert.equal(opensQuickOpen(key("p", {}), "other"), false);
});

test("focus inside xterm or the touch keyboard field counts as a console", () => {
  const el = (inside: string | null) => ({ closest: (sel: string) => (inside && sel.split(",").some((s) => s.trim() === inside) ? {} : null) });
  assert.equal(focusKind(el(".xterm")), "console");
  assert.equal(focusKind(el(".direct")), "console");
  assert.equal(focusKind(el(null)), "other");
  assert.equal(focusKind(null), "other");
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
