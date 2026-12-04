import { test } from "node:test";
import assert from "node:assert/strict";
import { MAX_HITS, searchFiles } from "../src/lib/fileSearch.ts";
import { mergeFiles } from "../src/lib/quickOpen.ts";

const files = ["routes/web.php", "app/Http/Controllers/RouteController.php", "resources/views/welcome.blade.php"];

const paths = (query: string, list = files) => searchFiles(list, query).rows.map((r) => `${r.dir ? "d" : "f"}:${r.path}`);

test("an empty filter finds nothing: the panel keeps its tree", () => {
  assert.deepEqual(searchFiles(files, ""), { rows: [], files: 0, folders: 0, more: false });
  assert.deepEqual(searchFiles(files, "   "), { rows: [], files: 0, folders: 0, more: false });
});

test("a filter searches the whole listing, not only the loaded tree: routes/web.php is found", () => {
  assert.ok(paths("web").includes("f:routes/web.php"));
});

test("files match by name, any case, as a substring", () => {
  assert.deepEqual(searchFiles(["routes/web.php"], "WEB").rows.map((r) => r.path), ["routes/web.php"]);
  assert.deepEqual(searchFiles(["routes/web.php"], "eb.p").rows.map((r) => r.path), ["routes/web.php"]);
  assert.deepEqual(searchFiles(["routes/web.php"], "wep").rows, [], "a subsequence is not a match");
});

test("folders match too, derived from the path prefixes and listed before the files", () => {
  assert.deepEqual(paths("routes"), ["d:routes"]);
  const rows = searchFiles(files, "controller").rows;
  assert.deepEqual(
    rows.map((r) => `${r.dir ? "d" : "f"}:${r.path}`),
    ["d:app/Http/Controllers", "f:app/Http/Controllers/RouteController.php"],
  );
  assert.equal(rows[1].name, "RouteController.php");
  assert.equal(rows[1].folder, "app/Http/Controllers", "a file row carries its parent path");
  assert.equal(rows[0].folder, "app/Http", "a folder row carries the folder above it");
});

test("every folder on the way to a match is a row once", () => {
  const list = ["a/b/c/one.ts", "a/b/c/two.ts"];
  assert.deepEqual(paths("b", list), ["d:a/b"]);
  assert.equal(searchFiles(list, "b").folders, 1);
});

test("rows are ordered by name, folders first, then by path", () => {
  const list = ["b/z.ts", "a/z.ts", "c/a.ts", "a/a.ts"];
  assert.deepEqual(paths("a", list), ["d:a", "f:a/a.ts", "f:c/a.ts"]);
  assert.deepEqual(paths("z", list), ["f:a/z.ts", "f:b/z.ts"]);
});

test("a long result is capped and says more matched", () => {
  const many = Array.from({ length: MAX_HITS + 5 }, (_, i) => `fdir/f${String(i).padStart(3, "0")}.ts`);
  const found = searchFiles(many, "f");
  assert.equal(found.rows.length, MAX_HITS);
  assert.equal(found.files, many.length);
  assert.equal(found.folders, 1);
  assert.equal(found.more, true);
  const whole = searchFiles(many, "f", MAX_HITS + 6);
  assert.equal(whole.rows.length, many.length + 1, "the folder that holds them is a row too");
  assert.equal(whole.more, false);
});

test("nothing matching finds nothing, and no folder is invented", () => {
  assert.deepEqual(searchFiles(["a/b.ts"], "zz").rows, []);
});

test("a file the capped listing left out is found once the daemon's name search adds it", () => {
  const listing = ["routes/web.php", "composer.json"];
  const merged = mergeFiles(listing, ["storage/logs/laravel.log"]);
  const found = searchFiles(merged, "laravel.log");
  assert.deepEqual(found.rows.map((r) => [r.path, r.dir]), [["storage/logs/laravel.log", false]], "the ignored log is a row");
  assert.equal(found.files, 1);
  assert.deepEqual(searchFiles(listing, "laravel.log").rows, [], "without the daemon's matches it is not there");
  // Its folders are rows too, so the panel can reveal the folder in the tree.
  assert.deepEqual(searchFiles(merged, "storage").rows.map((r) => `${r.dir ? "d" : "f"}:${r.path}`), ["d:storage"]);
  assert.deepEqual(searchFiles(merged, "logs").rows.map((r) => `${r.dir ? "d" : "f"}:${r.path}`), ["d:storage/logs"]);
});
