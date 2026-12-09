// The helpers panel's rules (agent-state-precision S11): Spanish copy for the daemon's states, and a stop only for a
// helper it can still change. Pure logic, so it is pinned here rather than through the component.
import { test } from "node:test";
import assert from "node:assert/strict";

import { canStop, helperKindLabel, helperStateDot, helperStateLabel, helpersSummary, sortHelpers, stopQuestion } from "../src/lib/helpers.ts";
import type { Helper, HelperState } from "../src/lib/api.ts";

const helper = (over: Partial<Helper> = {}): Helper => ({ kind: "job", id: "j1", state: "running", label: "Lint", ...over });

test("every state the daemon can report has Spanish copy and a dot", () => {
  const states: HelperState[] = ["queued", "running", "waiting", "done", "failed", "cancelled"];
  assert.deepEqual(states.map(helperStateLabel), ["En cola", "En marcha", "Esperando", "Terminado", "Falló", "Cancelado"]);
  assert.equal(helperStateDot("running"), "working", "only a running helper pulses");
  assert.equal(helperStateDot("failed"), "error", "a failure is red");
  assert.equal(helperStateDot("cancelled"), "idle");
});

test("a stop is offered for a running or queued helper only", () => {
  assert.equal(canStop(helper({ state: "running" })), true);
  assert.equal(canStop(helper({ state: "queued" })), true);
  for (const state of ["waiting", "done", "failed", "cancelled"] as HelperState[]) assert.equal(canStop(helper({ state })), false, state);
});

test("the rows name the registry that owns each helper", () => {
  assert.equal(helperKindLabel(helper({ kind: "subagent" })), "Subagente");
  assert.equal(helperKindLabel(helper({ kind: "job" })), "Tarea");
});

test("the title counts what is still going, and says so in Spanish", () => {
  assert.equal(helpersSummary([]), "Subagentes y tareas");
  assert.equal(helpersSummary([helper({ state: "done" })]), "Subagentes y tareas · nada en marcha");
  assert.equal(helpersSummary([helper({ state: "running" }), helper({ id: "t1", kind: "subagent", state: "running" }), helper({ id: "j2", state: "done" })]), "Subagentes y tareas · 2 en marcha");
});

test("a stop asks about the helper by its label, never by an id", () => {
  assert.equal(stopQuestion(helper({ kind: "subagent", label: "reviewer" })), "¿Detener el subagente «reviewer»?");
  assert.equal(stopQuestion(helper({ label: "Lint" })), "¿Detener la tarea «Lint»?");
});

test("what still needs the user or runs comes first, then failures, then what ended", () => {
  const states: HelperState[] = ["done", "failed", "running", "cancelled", "waiting", "queued", "done"];
  const list = states.map((state, i) => helper({ id: `h${i}`, state }));
  assert.deepEqual(sortHelpers(list).map((h) => h.id), ["h4", "h2", "h5", "h1", "h3", "h0", "h6"]);
  assert.deepEqual(list.map((h) => h.id), ["h0", "h1", "h2", "h3", "h4", "h5", "h6"], "the daemon's list is not changed");
});
