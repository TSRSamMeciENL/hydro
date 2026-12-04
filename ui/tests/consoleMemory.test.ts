import { test } from "node:test";
import assert from "node:assert/strict";
import { recallConsole, rememberConsole, type ConsoleMemory } from "../src/lib/tabs.ts";

const five = ["c1", "c2", "c3", "c4", "c5"];

test("the console remembered in a space comes back when you return to it", () => {
  const memory = rememberConsole({}, "main", "c2");
  assert.equal(recallConsole(memory, "main", five), "c2", "the second one, not the last");
});

test("a remembered console that is gone falls back to the first one of the space", () => {
  const memory = rememberConsole({}, "main", "c2");
  assert.equal(recallConsole(memory, "main", ["c1", "c3"]), "c1");
});

test("a space not visited yet (or after Hydro restarts, the memory is not saved) shows its first console", () => {
  assert.equal(recallConsole({}, "main", five), "c1", "the first one, not the last");
  assert.equal(recallConsole(rememberConsole({}, "other", "x2"), "main", five), "c1");
});

test("an empty console list recalls nothing", () => {
  assert.equal(recallConsole(rememberConsole({}, "main", "c2"), "main", []), null);
  assert.equal(recallConsole({}, "main", []), null);
});

test("remembering a console that is already remembered keeps the same object", () => {
  const empty: ConsoleMemory = {};
  const first = rememberConsole(empty, "main", "c2");
  assert.notEqual(first, empty, "the first memory is a new record");
  assert.equal(rememberConsole(first, "main", "c2"), first);
});

test("remembering in one space leaves the other spaces alone", () => {
  const memory = rememberConsole({}, "other", "x1");
  const next = rememberConsole(memory, "main", "c2");
  assert.equal(next.other, "x1");
  assert.equal(recallConsole(next, "other", ["x1", "x2"]), "x1");
  assert.equal(recallConsole(next, "main", five), "c2");
});
