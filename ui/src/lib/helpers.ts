// The helpers panel's copy and rules (agent-state-precision S11): the subagents and background jobs of a console's Pi,
// and which of them a stop can still change. The daemon hands the state over already mapped (a closed vocabulary), so
// nothing here reads a status word of its own.
import type { Helper, HelperState } from "./api";

/** Spanish copy of each state the daemon can report. */
const STATE_LABEL: Record<HelperState, string> = {
  queued: "En cola",
  running: "En marcha",
  waiting: "Esperando",
  done: "Terminado",
  failed: "Falló",
  cancelled: "Cancelado",
};

/** The chip's own class, from the app's state dots: only "working" pulses, and a failure is the one red dot. */
const STATE_DOT: Record<HelperState, string> = {
  queued: "starting",
  running: "working",
  waiting: "waiting",
  done: "done",
  failed: "error",
  cancelled: "idle",
};

export function helperStateLabel(state: HelperState): string {
  return STATE_LABEL[state] ?? "Sin estado";
}

export function helperStateDot(state: HelperState): string {
  return STATE_DOT[state] ?? "idle";
}

/** Running, or queued and not started yet: the two states a stop can still change. */
export function canStop(helper: Helper): boolean {
  return helper.state === "running" || helper.state === "queued";
}

/** Which registry of the agent owns it, in the row's small type. */
export function helperKindLabel(helper: Helper): string {
  return helper.kind === "subagent" ? "Subagente" : "Tarea";
}

/** The panel's title row: how many are still going, out of how many it lists. */
export function helpersSummary(helpers: Helper[]): string {
  const going = helpers.filter(canStop).length;
  if (helpers.length === 0) return "Sin tareas";
  return going === 0 ? "Ninguna en marcha" : `${going} en marcha`;
}

/** What a stop asks before it is sent. */
export function stopQuestion(helper: Helper): string {
  return `¿Detener ${helper.kind === "subagent" ? "el subagente" : "la tarea"} «${helper.label}»?`;
}
