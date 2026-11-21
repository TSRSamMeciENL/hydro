import type { AgentInfo, Console, Space } from "./api";

/** The console tab to show after closing `closing`: the active one stays, else its right neighbour, else its left. */
export function nextActive(ids: string[], closing: string, active: string | null): string | null {
  if (closing !== active) return active;
  const i = ids.indexOf(closing);
  return ids[i + 1] ?? ids[i - 1] ?? null;
}

/** Open files as tabs: a new one goes to the end, an open one stays where it is. */
export function openTab(tabs: string[], path: string): string[] {
  return tabs.includes(path) ? tabs : [...tabs, path];
}

export function closeTab(tabs: string[], path: string, active: string | null): { tabs: string[]; active: string | null } {
  return { tabs: tabs.filter((t) => t !== path), active: nextActive(tabs, path, active) };
}

export interface Banner {
  console: Console;
  agent: AgentInfo;
  /** Whether it is the console on screen; otherwise the banner offers to open it. */
  active: boolean;
}

/** The "needs a decision" banner: the active console's waiting agent, else the space's first waiting one. */
export function waitingBanner(space: Space | null, activeId: string | null, dismissed: ReadonlySet<string>): Banner | null {
  if (!space) return null;
  const waiting = space.consoles.filter((c) => c.agent?.state === "waiting" && !dismissed.has(c.id));
  const c = waiting.find((c) => c.id === activeId) ?? waiting[0];
  return c ? { console: c, agent: c.agent!, active: c.id === activeId } : null;
}

/** Dismissed banners stay hidden only while their agent keeps waiting. */
export function pruneDismissed(dismissed: ReadonlySet<string>, spaces: Space[]): Set<string> {
  const waiting = new Set(spaces.flatMap((s) => s.consoles.filter((c) => c.agent?.state === "waiting").map((c) => c.id)));
  return new Set([...dismissed].filter((id) => waiting.has(id)));
}
