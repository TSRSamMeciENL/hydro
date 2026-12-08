// The helpers panel's rules (agent-state-precision S11): Spanish copy for the daemon's states, and a stop only for a
// helper it can still change. Pure logic, so it is pinned here rather than through the component.
import { test } from "node:test";
import assert from "node:assert/strict";

import { canStop, helperKindLabel, helperStateDot, helperStateLabel, helpersSummary, stopQuestion } from "../src/lib/helpers.ts";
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
  assert.equal(helpersSummary([]), "Sin tareas");
  assert.equal(helpersSummary([helper({ state: "done" })]), "Ninguna en marcha");
  assert.equal(helpersSummary([helper({ state: "running" }), helper({ id: "t1", kind: "subagent", state: "running" }), helper({ id: "j2", state: "done" })]), "2 en marcha");
});

test("a stop asks about the helper by its label, never by an id", () => {
  assert.equal(stopQuestion(helper({ kind: "subagent", label: "reviewer" })), "¿Detener el subagente «reviewer»?");
  assert.equal(stopQuestion(helper({ label: "Lint" })), "¿Detener la tarea «Lint»?");
});
