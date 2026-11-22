import type { AgentInfo, AgentState } from "./api";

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

/** The waiting banner's headline: the agent's real question when it reported one, else that it needs a decision. */
export function waitingText(agent: AgentInfo): string {
  return agent.activity?.text ? `${agent.label}: ${agent.activity.text}` : `${agent.label} needs a decision`;
}
