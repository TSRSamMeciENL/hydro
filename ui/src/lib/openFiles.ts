// Open files on a phone (odd/tasks/sidebar-redesign.md): chips above the file, a bottom sheet listing them, and whether
// the file is on screen. Its own module, apart from the desktop's center tabs (tabs.ts), so the first load keeps only
// the desktop shell and this arrives with the Files chunk that shows it. No value imports — the node tests import this
// file directly, so the caller passes the tab rule (`tabs.ts`'s `nextActive`) in (references/ui-code.md).
import type { GitIndex, Tone } from "./explorer";

/** The console tab to show after closing `closing`: the active one stays, else its right neighbour, else its left
 *  (tabs.ts owns the rule; open files close the same way). */
export type NextTab = (ids: string[], closing: string, active: string | null) => string | null;

/** Open files as tabs: a new one goes to the end, an open one stays where it is. */
export function openTab(tabs: string[], path: string): string[] {
  return tabs.includes(path) ? tabs : [...tabs, path];
}

export function closeTab(
  tabs: string[],
  path: string,
  active: string | null,
  next: NextTab,
): { tabs: string[]; active: string | null } {
  return { tabs: tabs.filter((t) => t !== path), active: next(tabs, path, active) };
}

/** Open files on a phone: chips above the file, a bottom sheet listing them, and whether the file is on screen. */
export interface OpenFiles { tabs: string[]; active: string | null; viewing: boolean; sheet: boolean }
export type OpenFilesAction =
  | { type: "open"; path: string }
  | { type: "close"; path: string }
  | { type: "closeAll" }
  | { type: "sheet"; open: boolean };

export function openFiles(state: OpenFiles, action: OpenFilesAction, next: NextTab): OpenFiles {
  switch (action.type) {
    case "open":
      return { tabs: openTab(state.tabs, action.path), active: action.path, viewing: true, sheet: false };
    case "close": {
      const { tabs, active } = closeTab(state.tabs, action.path, state.active, next);
      return active ? { tabs, active, viewing: state.viewing, sheet: state.sheet } : { tabs, active, viewing: false, sheet: false };
    }
    case "closeAll":
      return { tabs: [], active: null, viewing: false, sheet: false };
    case "sheet":
      return { ...state, sheet: action.open && state.tabs.length > 0 };
  }
}

export interface OpenFileRow { path: string; name: string; folder: string; status: string | null; active: boolean }

const STATUS_WORDS: Record<Tone, string> = { mod: "modificado", new: "nuevo", del: "eliminado", conflict: "conflicto" };

/** The open files sheet: name, folder ("project root" at the top), git state and the file on screen. */
export function openFileRows(tabs: string[], active: string | null, git: GitIndex): OpenFileRow[] {
  return tabs.map((path) => {
    const i = path.lastIndexOf("/");
    const tone = git.files.get(path)?.tone;
    return { path, name: path.slice(i + 1), folder: i > 0 ? path.slice(0, i) : "raíz del proyecto", status: tone ? STATUS_WORDS[tone] : null, active: path === active };
  });
}
