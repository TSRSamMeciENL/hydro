import type { AgentInfo, AgentState } from "./api";

const LOOKS: Record<AgentState, { label: string; words: string }> = {
  working: { label: "Trabajando", words: "trabajando" },
  waiting: { label: "Te necesita", words: "esperando tu respuesta" },
  starting: { label: "Iniciando", words: "iniciando" },
  idle: { label: "Inactivo", words: "inactivo" },
  // A turn that stopped with an error: a state of its own, red, until the agent's next turn.
  error: { label: "Error", words: "se detuvo con error" },
};

/** How an agent's state reads on chips, rings and tab titles; the state itself is the chip/dot/ring class. */
export function agentLook(state: AgentState): { label: string; words: string } {
  return LOOKS[state];
}

/** The waiting banner's headline: the agent's real question when it reported one, else that it needs a decision. */
export function waitingText(agent: AgentInfo): string {
  return agent.activity?.text ? `${agent.label}: ${agent.activity.text}` : `${agent.label} necesita una decisión`;
}
