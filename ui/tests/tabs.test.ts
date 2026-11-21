import { test } from "node:test";
import assert from "node:assert/strict";
import { focusOnPick, nextActive, pruneDismissed, waitingBanner } from "../src/lib/tabs.ts";
import type { Console, Space } from "../src/lib/api.ts";

const con = (id: string, state?: "working" | "waiting"): Console => ({
  id,
  space_id: "s",
  title: `console ${id}`,
  exited: false,
  pid: 1,
  agent: state ? { kind: "pi", label: "Pi", pid: 2, state } : null,
});
const space = (...consoles: Console[]): Space => ({ id: "s", name: "proj", cwd: "/p", consoles });

test("closing the active console tab selects its right neighbour, else its left one", () => {
  assert.equal(nextActive(["a", "b", "c"], "b", "b"), "c");
  assert.equal(nextActive(["a", "b", "c"], "c", "c"), "b");
  assert.equal(nextActive(["a"], "a", "a"), null);
});

test("closing another console tab keeps the active one", () => {
  assert.equal(nextActive(["a", "b", "c"], "a", "c"), "c");
});

test("the banner shows the active console when its agent waits for you", () => {
  const b = waitingBanner(space(con("a", "waiting"), con("b", "waiting")), "b", new Set());
  assert.deepEqual(b && { id: b.console.id, active: b.active }, { id: "b", active: true });
});

test("otherwise the banner shows the first waiting agent of the space, marked as not active", () => {
  const b = waitingBanner(space(con("a"), con("b", "working"), con("c", "waiting")), "a", new Set());
  assert.deepEqual(b && { id: b.console.id, active: b.active }, { id: "c", active: false });
});

test("no banner without a waiting agent, without a space, or once dismissed", () => {
  assert.equal(waitingBanner(space(con("a", "working"), con("b")), "a", new Set()), null);
  assert.equal(waitingBanner(null, "a", new Set()), null);
  assert.equal(waitingBanner(space(con("a", "waiting")), "a", new Set(["a"])), null);
});

test("a dismissed banner comes back once its agent has worked again", () => {
  const dismissed = new Set(["a", "b", "gone"]);
  const kept = pruneDismissed(dismissed, [space(con("a", "waiting"), con("b", "working"))]);
  assert.deepEqual([...kept], ["a"]);
  assert.deepEqual([...dismissed], ["a", "b", "gone"], "the input set is not changed");
});

test("picking a console puts the cursor in it with a keyboard layout, never on touch or phone layouts", () => {
  assert.equal(focusOnPick(false, false), true, "desktop with a mouse: typing goes straight to the console");
  assert.equal(focusOnPick(true, false), false, "touch screen: focusing would raise the on-screen keyboard");
  assert.equal(focusOnPick(false, true), false, "phone layout");
  assert.equal(focusOnPick(true, true), false);
});
