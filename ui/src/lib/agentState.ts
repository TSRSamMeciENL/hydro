import type { AgentState } from "./api";

const LOOKS: Record<AgentState, { label: string; words: string }> = {
  working: { label: "Working", words: "working" },
  waiting: { label: "Needs you", words: "waiting for you" },
  starting: { label: "Starting", words: "starting" },
  idle: { label: "Idle", words: "idle" },
};

/** How an agent's state reads on chips, rings and tab titles; the state itself is the chip/dot/ring class. */
export function agentLook(state: AgentState): { label: string; words: string } {
  return LOOKS[state];
}
