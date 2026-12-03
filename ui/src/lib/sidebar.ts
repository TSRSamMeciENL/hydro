// The desktop sidebar and the console status line (phase 18 T4, artboard design/hydro-compact/06) and the phone's
// lists and console lines (T6, artboard 03): pure helpers, so the lazy chunks only wire them up. No value imports:
// the node tests import this file directly (ui-code.md).
import type { AgentActivity, AgentInfo, AgentState, Console, Space } from "./api";

/** A heading of the projects list: Windows ("This computer") or one WSL distro, with its spaces. */
export interface SpaceGroup {
  distro: string | null;
  label: string;
  spaces: Space[];
}

/** The project row's chip: the first letters of the first two words ("hydro-app" → "ha"), else the first two letters
 * of the only word ("exports" → "ex"), lowercase as artboard 06 draws it; "?" for a name without letters or digits. */
export function projectAvatar(name: string): string {
  const words = name.split(/[^\p{L}\p{N}\p{Extended_Pictographic}]+/u).filter(Boolean);
  const chars = words.length > 1 ? [...words[0]].slice(0, 1).concat([...words[1]].slice(0, 1)) : [...(words[0] ?? "")].slice(0, 2);
  return chars.join("").toLowerCase() || "?";
}

/** Windows spaces first as "This computer", then one group per WSL distro in the order they first appear; a group
 * without spaces is left out. The distro is the daemon's `Space.wsl`, else read from the cwd (older daemons). */
export function groupSpaces(spaces: readonly Space[], distroOf: (path: string) => string | null): SpaceGroup[] {
  const windows: SpaceGroup = { distro: null, label: "Este equipo", spaces: [] };
  const distros = new Map<string, SpaceGroup>();
  for (const s of spaces) {
    const distro = s.wsl?.distro ?? distroOf(s.cwd);
    if (!distro) {
      windows.spaces.push(s);
      continue;
    }
    const g = distros.get(distro);
    if (g) g.spaces.push(s);
    else distros.set(distro, { distro, label: distro, spaces: [s] });
  }
  return [windows, ...distros.values()].filter((g) => g.spaces.length);
}

/** The branch at the right of a project row: its name; "—" when git has none (not a repository, or a detached
 * HEAD: `GitStatus.branch` is null for both); nothing while it has not been fetched. */
export function branchLabel(branch: string | null | undefined): { text: string; title: string } {
  if (branch === undefined) return { text: "", title: "" };
  return branch === null ? { text: "—", title: "Sin rama: no es una carpeta git, o HEAD separado (detached)" } : { text: branch, title: `Rama ${branch}` };
}

/** A project row's badge: how many of its agents wait for you, else whether some work; `status` is `machineStatus`
 * (machines.ts), passed in so the counting and its words stay in one place. */
export function spaceBadge(
  space: Space,
  status: (spaces: readonly Space[]) => { tone: "waiting" | "working"; text: string } | null,
): { tone: "waiting" | "working"; count: number; text: string } | null {
  const s = status([space]);
  if (!s) return null;
  const count = space.consoles.filter((c) => c.agent?.state === s.tone).length;
  return { tone: s.tone, count, text: s.text };
}

/** "15s", "2m", "1h", "3d": how long ago an agent reported its activity (`AgentActivity.since`); "" without a valid
 * time. A time ahead of this clock counts as now. */
export function elapsedShort(since: string | undefined, now: number): string {
  const s = Math.max(0, (now - Date.parse(since ?? "")) / 1000);
  if (!Number.isFinite(s)) return "";
  if (s < 60) return `${Math.floor(s)} s`;
  if (s < 3600) return `${Math.floor(s / 60)} min`;
  return s < 86400 ? `${Math.floor(s / 3600)} h` : `${Math.floor(s / 86400)} d`;
}

/** The status line's "±7" next to the branch, with its tooltip; nothing when the tree is clean or not known. */
export function changedLabel(n: number | undefined): { text: string; title: string } | null {
  return n ? { text: `±${n}`, title: `${n} archivo${n === 1 ? "" : "s"} cambiado${n === 1 ? "" : "s"}` } : null;
}

// The left panel's rows (sidebar-redesign S1, artboard design/hydro-sidebar/01): one flat agents list read top to
// bottom, the project filter that appears once the list gets long, and the Agents header's counter.

/** The agents list's filter: the artboard draws it from 9 projects on, and not with the 3 of its first case. */
export function showsProjectFilter(projects: number): boolean {
  return projects > 8;
}

/** Whether a project matches the filter box: its name or its path, ignoring case; an empty box shows everything. */
export function matchesProject(space: Space, query: string): boolean {
  const q = query.trim().toLowerCase();
  return !q || space.name.toLowerCase().includes(q) || space.cwd.toLowerCase().includes(q);
}

/** The Agents header's amber counter, in words that agree with the number; nothing while no agent waits. */
export function needYou(n: number): string {
  return n ? `${n} te necesita${n === 1 ? "" : "n"}` : "";
}

/** One row of the left panel's agents list: always two lines (project and console, then the activity on one line). */
export interface SidebarAgentRow {
  /** The console's id: what the row opens, and its key in the list. */
  key: string;
  project: string;
  console: string;
  state: AgentState;
  /** What it is doing and how long ago it said so; else its state in words (`agentLook`), so the line is never empty. */
  activity: string;
  /** The row's tooltip: the activity, since the row truncates it with an ellipsis. */
  title: string;
}

/** The agents list, in the order it is handed (top to bottom: the first agent sits right under the header, never
 * reversed and never regrouped, S1: "Los agentes deben estar de arriba hacia abajo"). Its second line is never empty
 * (sidebar-redesign S10): the last activity, else the state in words (`words`, agentState.ts `agentLook().label`, passed
 * in because this file takes no value imports). */
export function agentRows(
  agents: readonly { space: Space; console: Console; agent: AgentInfo }[],
  now: number,
  words: (state: AgentState) => string,
): SidebarAgentRow[] {
  return agents.map(({ space, console, agent }) => {
    const activity = agent.activity ? activityAgo(agent.activity, now) : words(agent.state);
    return { key: console.id, project: space.name, console: consoleName(console), state: agent.state, activity, title: activity };
  });
}

// The phone (phase 18 T6, artboard design/hydro-compact/03): what its rows, console chips and the lines around the
// terminal say. Only what the daemon reports: an agent's state and `activity`, the space's consoles and branch.

/** A console's label: the user's name when it has one, else its automatic title (`consoleLabel` in consoleTabs.ts,
 * repeated as a local because the node tests import this file without value imports, ui-code.md). */
const consoleName = (c: Console) => c.name?.trim() || c.title;

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
/** "Editing pairing.ts · 2m", or the text alone without a valid time. */
const activityAgo = (a: AgentActivity, now: number) => [a.text, elapsedShort(a.since, now)].filter(Boolean).join(" · ");
const needsDecision = (a: AgentInfo) => a.activity?.text || `${a.label} necesita una decisión`;

/** A phone project row (screen 2): a waiting lead agent's question, a working one's activity, else the branch and how
 * many consoles; `tone` is the chip at its right (only waiting and working get one). `lead` is mobile.ts `leadAgent`. */
export function projectRow(
  space: Space,
  lead: AgentInfo | null,
  branch: string | null | undefined,
  now: number,
): { tone: "waiting" | "working" | null; text: string; branch: string; consoles: string } {
  const tone = lead?.state === "waiting" || lead?.state === "working" ? lead.state : null;
  const text = tone === "waiting" ? needsDecision(lead!) : tone === "working" && lead!.activity ? activityAgo(lead!.activity, now) : "";
  return { tone, text, branch: branch ?? "", consoles: space.consoles.length ? plural(space.consoles.length, "consola") : "sin consolas" };
}

/** A phone console chip (screen 3): the console's label, its agent's icon and state dot, the WSL distro; `name` says
 * the state in words (`look` is agentState.ts `agentLook(s).label`), since the dot is colour and shape only. */
export function consoleChip(
  c: Console,
  look: (s: AgentState) => string,
): { label: string; kind: string | null; dot: AgentState | null; wsl: string | null; name: string } {
  const a = c.agent;
  const label = consoleName(c);
  const name = [label, a ? `${a.label}: ${look(a.state)}` : c.exited ? "finalizada" : "", c.wsl ? `WSL ${c.wsl}` : ""].filter(Boolean).join(", ");
  return { label, kind: a?.kind ?? null, dot: a?.state ?? null, wsl: c.wsl ?? null, name };
}

/** The right side of the phone's status line above the key bar: the agent's activity and how long ago, else its name
 * (its state is in the top bar), else the console's title. */
export function statusText(agent: AgentInfo | null, c: Console, now: number): { text: string; title: string } {
  if (agent?.activity) return { text: activityAgo(agent.activity, now), title: agent.activity.text };
  const label = consoleName(c);
  const text = agent ? agent.label : c.exited ? `${label} · finalizada` : label;
  return { text, title: text };
}

/** The bar pinned above the terminal while the console's agent waits (screen 4): its question, else that it needs a
 * decision, and since when; nothing in any other state. */
export function questionBar(agent: AgentInfo | null, now: number): { text: string; ago: string } | null {
  if (agent?.state !== "waiting") return null;
  return { text: needsDecision(agent), ago: agent.activity ? elapsedShort(agent.activity.since, now) : "" };
}
