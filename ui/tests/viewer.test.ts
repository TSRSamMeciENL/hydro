// The file viewer (phase 13, S7): what reloads a file — and so resets its scroll — and what keeps it on screen.
import { test } from "node:test";
import assert from "node:assert/strict";
import { keepsScroll, viewKey } from "../src/lib/viewerScroll.ts";

test("a spaces or git status refresh keeps the open file and its scroll", () => {
  // Every refresh hands the viewer a new space object with the same id.
  const before = { id: "s1", name: "hydro", consoles: [] };
  const after = { ...before, consoles: [{ id: "c1" }] };
  assert.equal(keepsScroll(viewKey(before.id, "src/main.rs"), viewKey(after.id, "src/main.rs")), true);
});

test("opening a different file, or the same path in another space, starts at the top", () => {
  const shown = viewKey("s1", "src/main.rs");
  assert.equal(keepsScroll(shown, viewKey("s1", "src/lib.rs")), false);
  assert.equal(keepsScroll(shown, viewKey("s2", "src/main.rs")), false);
  assert.equal(keepsScroll(null, shown), false, "the first file opened loads");
});

test("the key tells apart paths that a plain join would mix up", () => {
  assert.notEqual(viewKey("a", "b/c"), viewKey("a/b", "c"));
});
