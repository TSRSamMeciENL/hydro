// Phone navigation as plain data (design/hydro-material/03-mobile.html, 07-mobile-files.html): machines first,
// then a machine's projects, then a project with its bottom navigation. The place is saved per device.
import type { AgentInfo, Space } from "./api";

/** The phone's top level: its bottom navigation on the machines and projects screens (Processes is in a machine's menu). */
export type Section = "machines" | "agents" | "alerts" | "settings";
/** A project's bottom navigation. */
export type ProjectTab = "consoles" | "agents" | "review" | "files" | "history";
export type Nav =
  | { screen: "home"; section: Section }
  | { screen: "projects"; machine: string }
  | { screen: "project"; machine: string; space: string; tab: ProjectTab };
type Store = Pick<Storage, "getItem" | "setItem">;

const KEY = "hydro.mobile";
const SECTIONS: Section[] = ["machines", "agents", "alerts", "settings"];
const TABS: ProjectTab[] = ["consoles", "agents", "review", "files", "history"];

export function home(section: Section = "machines"): Nav {
  return { screen: "home", section };
}

export function machineProjects(machine: string): Nav {
  return { screen: "projects", machine };
}

export function project(machine: string, space: string, tab: ProjectTab = "consoles"): Nav {
  return { screen: "project", machine, space, tab };
}

/** Another tab of the open project; anywhere else it changes nothing. */
export function withTab(nav: Nav, tab: ProjectTab): Nav {
  return nav.screen === "project" ? { ...nav, tab } : nav;
}

/** One step up: project → its machine's projects → machines. Machines is where back ends. */
export function back(nav: Nav): Nav {
  return nav.screen === "project" ? machineProjects(nav.machine) : home();
}

/** How far from machines a screen is; each step forward is one browser history entry. */
export function depth(nav: Nav): number {
  return nav.screen === "project" ? 2 : nav.screen === "projects" ? 1 : 0;
}

/** Steps back until the screen is no deeper than `target`. */
export function backTo(nav: Nav, target: number): Nav {
  while (depth(nav) > target) nav = back(nav);
  return nav;
}

/** The closest screen that still exists once machines or spaces change; `spaces` is null until loaded. */
export function reconcile(nav: Nav, machines: readonly string[], spaces: readonly string[] | null): Nav {
  if (nav.screen === "home") return nav;
  if (!machines.includes(nav.machine)) return home();
  if (nav.screen === "project" && spaces && !spaces.includes(nav.space)) return machineProjects(nav.machine);
  return nav;
}

function valid(v: unknown): Nav | null {
  if (!v || typeof v !== "object") return null;
  const n = v as Record<string, unknown>;
  const str = (x: unknown): x is string => typeof x === "string" && x !== "";
  if (n.screen === "home") return SECTIONS.includes(n.section as Section) ? home(n.section as Section) : null;
  if (!str(n.machine)) return null;
  if (n.screen === "projects") return machineProjects(n.machine);
  if (n.screen === "project" && str(n.space) && TABS.includes(n.tab as ProjectTab)) return project(n.machine, n.space, n.tab as ProjectTab);
  return null;
}

export function loadNav(store: Pick<Storage, "getItem">): Nav {
  try {
    return valid(JSON.parse(store.getItem(KEY) ?? "null")) ?? home();
  } catch {
    return home();
  }
}

export function saveNav(store: Store, nav: Nav): void {
  store.setItem(KEY, JSON.stringify(nav));
}

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

/** "feat/phase6 · 3 consolas"; folders outside git have no branch. */
export function projectDetail(branch: string | null, consoles: number): string {
  return [branch, consoles ? plural(consoles, "consola") : "sin consolas"].filter(Boolean).join(" · ");
}

/** "DESKTOP-1 › proyect-hydro": where an agent runs, so a notification that opens it never hides the project. */
export function projectLine(machine: string | undefined, project: string): string {
  return machine ? `${machine} › ${project}` : project;
}

/** The agent a project row shows: the one waiting for you, else the first one. */
export function leadAgent(space: Space): AgentInfo | null {
  const agents = space.consoles.flatMap((c) => (c.agent ? [c.agent] : []));
  return agents.find((a) => a.state === "waiting") ?? agents[0] ?? null;
}
