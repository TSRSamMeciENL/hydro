// Restoring a project's saved consoles when it is opened (odd/tasks/restore-consoles.md S2, S3): the rules live in
// restoreConsoles.ts, the component only wires them up, so they are tested here through the module's own functions.
import { test } from "node:test";
import assert from "node:assert/strict";
import { firstRestored, markAsked, markRestoring, restoredConsoles, shouldRestore, type RestoreTries } from "../src/lib/restoreConsoles.ts";

const consoleOf = (id: string) => ({ id, space_id: "s1", title: `consola ${id}`, exited: false, pid: null, agent: null });

test("a project opened with no consoles asks hydrod to bring back the ones it saved", () => {
  assert.equal(shouldRestore({ id: "s1", consoles: [] }, {}), true);
});

test("a project that already has a console is never asked, so live consoles are never doubled", () => {
  assert.equal(shouldRestore({ id: "s1", consoles: [consoleOf("c1")] }, {}), false, "not even the first time it is opened");
  assert.equal(shouldRestore({ id: "s1", consoles: [consoleOf("c1")] }, { s1: "restoring" }), false);
});

test("a project is not asked twice while its restore is in flight", () => {
  assert.equal(shouldRestore({ id: "s1", consoles: [] }, markRestoring({}, "s1")), false);
});

test("a project that already answered is not asked again, and another project still is", () => {
  const tries = markAsked(markRestoring({}, "s1"), "s1");
  assert.equal(tries.s1, "asked");
  assert.equal(shouldRestore({ id: "s1", consoles: [] }, tries), false, "an `[]` answer is remembered for the session");
  assert.equal(shouldRestore({ id: "s2", consoles: [] }, tries), true, "the memo is per space");
});

test("the memo keeps the same record when the space is already in it", () => {
  const empty: RestoreTries = {};
  const restoring = markRestoring(empty, "s1");
  assert.notEqual(restoring, empty, "the first call is a new record");
  assert.equal(markRestoring(restoring, "s1"), restoring, "a second open while the call is out changes nothing");
  const asked = markAsked(restoring, "s1");
  assert.equal(asked.s1, "asked", "the answer settles the call that was out");
  assert.equal(markAsked(asked, "s1"), asked, "settling an asked space changes nothing");
  assert.equal(markAsked(empty, "s1").s1, "asked", "a failed call settles it too");
});

test("an empty answer, an older daemon's 404 or a failed call restore nothing, so an empty project keeps today's look", () => {
  assert.deepEqual(restoredConsoles([]), []);
  assert.deepEqual(restoredConsoles(null), [], "no answer at all: an older daemon's 404/405 or a network failure");
  assert.deepEqual(restoredConsoles(undefined), []);
  assert.deepEqual(restoredConsoles({ error: "espacio no encontrado" }), [], "a 404 body is not a console list");
  assert.equal(firstRestored([]), null, "nothing to make active: the project keeps its own empty state");
});

test("the consoles the daemon answers come back in its order and the first one is the one the project opens on", () => {
  const answer = restoredConsoles([consoleOf("a"), consoleOf("b"), consoleOf("c")]);
  assert.deepEqual(answer.map((c) => c.id), ["a", "b", "c"]);
  assert.equal(firstRestored(answer), "a", "the first restored console, not the last as a live project shows");
});
