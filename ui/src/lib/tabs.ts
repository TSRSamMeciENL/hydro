import type { AgentInfo, Console, Space } from "./api";
import type { GitIndex, Tone } from "./explorer";

/** The console tab to show after closing `closing`: the active one stays, else its right neighbour, else its left. */
export function nextActive(ids: string[], closing: string, active: string | null): string | null {
  if (closing !== active) return active;
  const i = ids.indexOf(closing);
  return ids[i + 1] ?? ids[i - 1] ?? null;
}

/**
 * Whether picking a console (its tab, a space or an agent) puts the cursor in it. With a keyboard it does, so typing
 * does not go to the button that was clicked; on touch screens and phones it would raise the on-screen keyboard.
 */
export function focusOnPick(touch: boolean, phone: boolean): boolean {
  return !touch && !phone;
}

/** Open files as tabs: a new one goes to the end, an open one stays where it is. */
export function openTab(tabs: string[], path: string): string[] {
  return tabs.includes(path) ? tabs : [...tabs, path];
}

export function closeTab(tabs: string[], path: string, active: string | null): { tabs: string[]; active: string | null } {
  return { tabs: tabs.filter((t) => t !== path), active: nextActive(tabs, path, active) };
}

/** Open files on a phone: chips above the file, a bottom sheet listing them, and whether the file is on screen. */
export interface OpenFiles { tabs: string[]; active: string | null; viewing: boolean; sheet: boolean }
export type OpenFilesAction =
  | { type: "open"; path: string }
  | { type: "close"; path: string }
  | { type: "closeAll" }
  | { type: "sheet"; open: boolean };

export function openFiles(state: OpenFiles, action: OpenFilesAction): OpenFiles {
  switch (action.type) {
    case "open":
      return { tabs: openTab(state.tabs, action.path), active: action.path, viewing: true, sheet: false };
    case "close": {
      const { tabs, active } = closeTab(state.tabs, action.path, state.active);
      return active ? { tabs, active, viewing: state.viewing, sheet: state.sheet } : { tabs, active, viewing: false, sheet: false };
    }
    case "closeAll":
      return { tabs: [], active: null, viewing: false, sheet: false };
    case "sheet":
      return { ...state, sheet: action.open && state.tabs.length > 0 };
  }
}

export interface OpenFileRow { path: string; name: string; folder: string; status: string | null; active: boolean }

const STATUS_WORDS: Record<Tone, string> = { mod: "modified", new: "new", del: "deleted", conflict: "conflict" };

/** The open files sheet: name, folder ("project root" at the top), git state and the file on screen. */
export function openFileRows(tabs: string[], active: string | null, git: GitIndex): OpenFileRow[] {
  return tabs.map((path) => {
    const i = path.lastIndexOf("/");
    const tone = git.files.get(path)?.tone;
    return { path, name: path.slice(i + 1), folder: i > 0 ? path.slice(0, i) : "project root", status: tone ? STATUS_WORDS[tone] : null, active: path === active };
  });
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
