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
  const windows: SpaceGroup = { distro: null, label: "This computer", spaces: [] };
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
  return branch === null ? { text: "—", title: "No branch: not a git folder, or a detached HEAD" } : { text: branch, title: `Branch ${branch}` };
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
  if (s < 60) return `${Math.floor(s)}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m`;
  return s < 86400 ? `${Math.floor(s / 3600)}h` : `${Math.floor(s / 86400)}d`;
}

/** The status line's "±7" next to the branch, with its tooltip; nothing when the tree is clean or not known. */
export function changedLabel(n: number | undefined): { text: string; title: string } | null {
  return n ? { text: `±${n}`, title: `${n} changed file${n === 1 ? "" : "s"}` } : null;
}

// The phone (phase 18 T6, artboard design/hydro-compact/03): what its rows, console chips and the lines around the
// terminal say. Only what the daemon reports: an agent's state and `activity`, the space's consoles and branch.

/** A console's label: the user's name when it has one, else its automatic title (`consoleLabel` in consoleTabs.ts,
 * repeated as a local because the node tests import this file without value imports, ui-code.md). */
const consoleName = (c: Console) => c.name?.trim() || c.title;

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
/** "Editing pairing.ts · 2m", or the text alone without a valid time. */
const activityAgo = (a: AgentActivity, now: number) => [a.text, elapsedShort(a.since, now)].filter(Boolean).join(" · ");
const needsDecision = (a: AgentInfo) => a.activity?.text || `${a.label} needs a decision`;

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
  return { tone, text, branch: branch ?? "", consoles: space.consoles.length ? plural(space.consoles.length, "console") : "no consoles" };
}

/** A phone console chip (screen 3): the console's label, its agent's icon and state dot, the WSL distro; `name` says
 * the state in words (`look` is agentState.ts `agentLook(s).label`), since the dot is colour and shape only. */
export function consoleChip(
  c: Console,
  look: (s: AgentState) => string,
): { label: string; kind: string | null; dot: AgentState | null; wsl: string | null; name: string } {
  const a = c.agent;
  const label = consoleName(c);
  const name = [label, a ? `${a.label}: ${look(a.state)}` : c.exited ? "exited" : "", c.wsl ? `WSL ${c.wsl}` : ""].filter(Boolean).join(", ");
  return { label, kind: a?.kind ?? null, dot: a?.state ?? null, wsl: c.wsl ?? null, name };
}

/** The right side of the phone's status line above the key bar: the agent's activity and how long ago, else its name
 * (its state is in the top bar), else the console's title. */
export function statusText(agent: AgentInfo | null, c: Console, now: number): { text: string; title: string } {
  if (agent?.activity) return { text: activityAgo(agent.activity, now), title: agent.activity.text };
  const label = consoleName(c);
  const text = agent ? agent.label : c.exited ? `${label} · exited` : label;
  return { text, title: text };
}

/** The bar pinned above the terminal while the console's agent waits (screen 4): its question, else that it needs a
 * decision, and since when; nothing in any other state. */
export function questionBar(agent: AgentInfo | null, now: number): { text: string; ago: string } | null {
  if (agent?.state !== "waiting") return null;
  return { text: needsDecision(agent), ago: agent.activity ? elapsedShort(agent.activity.since, now) : "" };
}
