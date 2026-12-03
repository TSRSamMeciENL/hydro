// The console tabs' names and order (spec odd/tasks/console-tabs.md S5, S6): the pure rules the strip's drag, its
// inline rename and the phone's long-press menu wire up.
import { test } from "node:test";
import assert from "node:assert/strict";
import type { Console } from "../src/lib/api.ts";
import { checkName, consoleLabel, dropConsole, dropIndex, moveBounds, moveBy, moveConsole, NAME_MAX, orderConsoles } from "../src/lib/consoleTabs.ts";

const con = (id: string, title: string, name?: string): Console => ({ id, space_id: "s1", title, exited: false, pid: 1, agent: null, ...(name === undefined ? {} : { name }) });

test("a console is labelled with its name, else its automatic title; a blank name is no name", () => {
  assert.equal(consoleLabel(con("c1", "api-work")), "api-work");
  assert.equal(consoleLabel(con("c2", "api-work", "Backend")), "Backend");
  assert.equal(consoleLabel(con("c3", "api-work", "  Backend  ")), "Backend", "the name is trimmed");
  assert.equal(consoleLabel(con("c4", "api-work", "   ")), "api-work", "a blank name falls back to the title");
  assert.equal(consoleLabel(con("c5", "api-work", "")), "api-work");
});

test("the name check matches the daemon: trimmed, at most 64 characters, no control characters, empty clears", () => {
  assert.deepEqual(checkName("Backend"), { ok: true, name: "Backend" });
  assert.deepEqual(checkName("  Backend  "), { ok: true, name: "Backend" }, "trimmed before saving");
  assert.deepEqual(checkName("   "), { ok: true, name: null }, "empty clears back to the automatic title");
  assert.deepEqual(checkName(""), { ok: true, name: null });
  assert.deepEqual(checkName("x".repeat(NAME_MAX)), { ok: true, name: "x".repeat(NAME_MAX) }, "64 characters are fine");
  assert.deepEqual(checkName(` ${"x".repeat(NAME_MAX)} `), { ok: true, name: "x".repeat(NAME_MAX) }, "the trim comes first");
  assert.deepEqual(checkName("x".repeat(NAME_MAX + 1)), { ok: false, error: "Un nombre puede tener como máximo 64 caracteres." });
  assert.deepEqual(checkName("api\u0007work"), { ok: false, error: "Un nombre no puede tener caracteres de control." }, "C0");
  assert.deepEqual(checkName("api\nwork"), { ok: false, error: "Un nombre no puede tener caracteres de control." });
  assert.deepEqual(checkName("api\u009bwork"), { ok: false, error: "Un nombre no puede tener caracteres de control." }, "C1");
  assert.deepEqual(checkName("año 🚀"), { ok: true, name: "año 🚀" }, "accents and emoji are not control characters");
});

test("moving a console puts it at the asked index, clamped, and nothing moves without a change", () => {
  assert.deepEqual(moveConsole(["a", "b", "c", "d"], "b", 3), ["a", "c", "d", "b"]);
  assert.deepEqual(moveConsole(["a", "b", "c", "d"], "d", 0), ["d", "a", "b", "c"]);
  assert.deepEqual(moveConsole(["a", "b", "c"], "a", 9), ["b", "c", "a"], "past the end: the last place");
  assert.deepEqual(moveConsole(["a", "b", "c"], "c", -4), ["c", "a", "b"], "before the start: the first place");
  const ids = ["a", "b", "c"];
  assert.equal(moveConsole(ids, "b", 1), ids, "same identity when it does not move");
  assert.equal(moveConsole(ids, "b", 0) === ids, false);
  assert.equal(moveConsole(ids, "zz", 0), ids, "an unknown console changes nothing");
  assert.deepEqual(moveConsole([], "a", 0), []);
});

test("one step left or right stops at the ends", () => {
  assert.deepEqual(moveBy(["a", "b", "c"], "b", -1), ["b", "a", "c"]);
  assert.deepEqual(moveBy(["a", "b", "c"], "b", 1), ["a", "c", "b"]);
  const ids = ["a", "b", "c"];
  assert.equal(moveBy(ids, "a", -1), ids, "the first console cannot move left");
  assert.equal(moveBy(ids, "c", 1), ids, "the last one cannot move right");
  assert.equal(moveBy(ids, "zz", 1), ids);
});

test("the phone's Move left/Move right are disabled at the ends", () => {
  assert.deepEqual(moveBounds(["a", "b", "c"], "a"), { left: false, right: true });
  assert.deepEqual(moveBounds(["a", "b", "c"], "b"), { left: true, right: true });
  assert.deepEqual(moveBounds(["a", "b", "c"], "c"), { left: true, right: false });
  assert.deepEqual(moveBounds(["a"], "a"), { left: false, right: false }, "a single console cannot move");
  assert.deepEqual(moveBounds([], "a"), { left: false, right: false });
});

test("a drop names the slot past every tab whose middle the pointer went by", () => {
  assert.equal(dropIndex([50, 150, 250], 10), 0, "before the first middle");
  assert.equal(dropIndex([50, 150, 250], 60), 1);
  assert.equal(dropIndex([50, 150, 250], 150), 2, "past the middle moves past that tab");
  assert.equal(dropIndex([50, 150, 250], 400), 3, "past the last one: the end");
  assert.equal(dropIndex([], 10), 0);
});

test("dropping a console in a slot is the order the strip then sends", () => {
  const ids = ["a", "b", "c", "d"];
  assert.deepEqual(dropConsole(ids, "a", 0), ids, "dropped where it was");
  assert.deepEqual(dropConsole(ids, "a", 1), ids, "dropped just after itself");
  assert.deepEqual(dropConsole(ids, "a", 3), ["b", "c", "a", "d"], "the slot counts before the drag takes its tab out");
  assert.deepEqual(dropConsole(ids, "d", 0), ["d", "a", "b", "c"]);
  assert.deepEqual(dropConsole(ids, "c", 4), ["a", "b", "d", "c"], "the last slot is the end");
  assert.equal(dropConsole(ids, "zz", 2), ids);
});

test("an optimistic order keeps the consoles' data; the same array when nothing changes", () => {
  const consoles = [con("c1", "a"), con("c2", "b"), con("c3", "c")];
  assert.deepEqual(orderConsoles(consoles, ["c3", "c1", "c2"]).map((c) => c.id), ["c3", "c1", "c2"]);
  assert.equal(orderConsoles(consoles, ["c3", "c1", "c2"])[0], consoles[2], "the same console objects");
  assert.equal(orderConsoles(consoles, ["c1", "c2", "c3"]), consoles, "same identity when the order already matches");
  assert.deepEqual(orderConsoles(consoles, ["c2"]).map((c) => c.id), ["c2", "c1", "c3"], "a console the order leaves out stays, after");
  assert.equal(orderConsoles(consoles, ["c1", "c2", "c3", "zz"]), consoles, "an id the space does not have changes nothing");
});
