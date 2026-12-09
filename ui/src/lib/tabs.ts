import type { AgentInfo, Console, Space } from "./api";

/** The console tab to show after closing `closing`: the active one stays, else its right neighbour, else its left. */
export function nextActive(ids: string[], closing: string, active: string | null): string | null {
  if (closing !== active) return active;
  const i = ids.indexOf(closing);
  return ids[i + 1] ?? ids[i - 1] ?? null;
}

/** The console each space was left on, so coming back to it restores that one instead of the first. */
export type ConsoleMemory = Record<string, string>;

/** Remembers `consoleId` as the console `spaceId` comes back to; the same object when it already is. */
export function rememberConsole(memory: ConsoleMemory, spaceId: string, consoleId: string): ConsoleMemory {
  return memory[spaceId] === consoleId ? memory : { ...memory, [spaceId]: consoleId };
}

/**
 * The console to show in a space: the remembered one while it is still there, else the first one. The memory lives
 * only while the page does, so a space opened after Hydro restarts shows its first console.
 */
export function recallConsole(memory: ConsoleMemory, spaceId: string, consoleIds: string[]): string | null {
  const remembered = memory[spaceId];
  return remembered !== undefined && consoleIds.includes(remembered) ? remembered : (consoleIds[0] ?? null);
}

/**
 * Whether picking a console (its tab, a space or an agent) puts the cursor in it. With a keyboard it does, so typing
 * does not go to the button that was clicked; on touch screens and phones it would raise the on-screen keyboard.
 */
export function focusOnPick(touch: boolean, phone: boolean): boolean {
  return !touch && !phone;
}

/**
 * Desktop: open files are tabs of the center strip, after the consoles; `file` is the one on screen, null the console.
 * `preview` is the one tab a single click in Files replaced last (italic); absent when every tab is kept, as older
 * clients saved them.
 */
export interface CenterFiles { files: string[]; file: string | null; preview?: string }
export type CenterState = Record<string, CenterFiles>;
export const NO_FILES: CenterFiles = { files: [], file: null };

const center = (files: string[], file: string | null, preview?: string | null): CenterFiles =>
  preview && files.includes(preview) ? { files, file, preview } : { files, file };

/**
 * Puts a file on screen. An open one only gets the focus (opening to keep also keeps its preview tab); a new one in
 * `preview` takes the place of the preview tab, else it goes to the end.
 */
export function openCenterFile(c: CenterFiles, path: string, preview = false): CenterFiles {
  if (c.files.includes(path)) return center(c.files, path, preview || c.preview !== path ? c.preview : null);
  if (!preview) return center([...c.files, path], path, c.preview);
  const i = c.preview ? c.files.indexOf(c.preview) : -1;
  return center(i < 0 ? [...c.files, path] : c.files.map((f, j) => (j === i ? path : f)), path, path);
}

/** A double click on the preview tab or its first edit keeps it. */
export const pinCenterFile = (c: CenterFiles, path: string): CenterFiles => (c.preview === path ? center(c.files, c.file) : c);

export const pickCenterConsole = (c: CenterFiles): CenterFiles => center(c.files, null, c.preview);

/** Closing a center tab follows the console tab rule over the whole strip: consoles, then files. */
export function closeCenterTab(
  c: CenterFiles,
  consoles: string[],
  activeConsole: string | null,
  tab: { file: string } | { console: string },
): { files: CenterFiles; console: string | null } {
  const strip = [...consoles.map((id) => `c:${id}`), ...c.files.map((p) => `f:${p}`)];
  const on = c.file !== null ? `f:${c.file}` : activeConsole && `c:${activeConsole}`;
  const closing = "file" in tab ? `f:${tab.file}` : `c:${tab.console}`;
  const next = nextActive(strip, closing, on);
  const files = "file" in tab ? c.files.filter((p) => p !== tab.file) : c.files;
  const left = "console" in tab ? consoles.filter((id) => id !== tab.console) : consoles;
  if (next?.startsWith("f:")) {
    const console = "console" in tab ? nextActive(consoles, tab.console, activeConsole) : activeConsole;
    return { files: center(files, next.slice(2), c.preview), console: console && left.includes(console) ? console : (left.at(-1) ?? null) };
  }
  return { files: center(files, null, c.preview), console: next ? next.slice(2) : null };
}

/**
 * Closing several file tabs at once (a confirmed delete in Files): the strip's next-tab rule applies to each, in the
 * order they are given, and the file on screen hands over to its neighbour or back to the console. The same files
 * object comes back when none of `paths` was open.
 */
export function closeCenterFiles(
  c: CenterFiles,
  consoles: string[],
  activeConsole: string | null,
  paths: string[],
): { files: CenterFiles; console: string | null } {
  let files = c;
  let console = activeConsole;
  for (const path of paths) {
    if (!files.files.includes(path)) continue;
    const next = closeCenterTab(files, consoles, console, { file: path });
    files = next.files;
    console = next.console;
  }
  return { files, console };
}

/** The exact key App keeps an unsaved file under: its space id and path. */
export const dirtyKey = (spaceId: string, path: string) => `${spaceId}\n${path}`;

/**
 * Unsaved marks after a tree change: those of `from` (or under it) follow a rename to `to`, or go with a delete
 * (`to` null). A path is inside `from` only after a `/`, so `ab` is not inside `a`. Other spaces are untouched.
 */
export function moveDirty(dirty: Record<string, true>, spaceId: string, from: string, to: string | null): Record<string, true> {
  const prefix = `${spaceId}\n`;
  const out: Record<string, true> = {};
  let changed = false;
  for (const [key, on] of Object.entries(dirty)) {
    if (!key.startsWith(prefix)) {
      out[key] = on;
      continue;
    }
    const path = key.slice(prefix.length);
    const move = path === from || path.startsWith(`${from}/`) ? (to === null ? null : `${to}${path.slice(from.length)}`) : path;
    if (move !== path) changed = true;
    if (move !== null) out[move === path ? key : `${prefix}${move}`] = on;
  }
  return changed ? out : dirty;
}

const CENTER_KEY = "hydro.centerFiles";

/** The file tabs saved per space; anything unreadable counts as none. */
export function loadCenter(store: Pick<Storage, "getItem">): CenterState {
  let saved: unknown;
  try {
    saved = JSON.parse(store.getItem(CENTER_KEY) ?? "{}");
  } catch {
    return {};
  }
  const state: CenterState = {};
  if (!saved || typeof saved !== "object" || Array.isArray(saved)) return state;
  for (const [id, v] of Object.entries(saved)) {
    const files = Array.isArray(v?.files) ? v.files.filter((p: unknown) => typeof p === "string") : [];
    if (files.length) state[id] = center(files, files.includes(v.file) ? v.file : null, typeof v.preview === "string" ? v.preview : null);
  }
  return state;
}

export function saveCenter(store: Pick<Storage, "setItem">, state: CenterState): void {
  store.setItem(CENTER_KEY, JSON.stringify(Object.fromEntries(Object.entries(state).filter(([, c]) => c.files.length))));
}

/** Without the spaces that are gone; the same object when none is. */
export function pruneCenter(state: CenterState, spaceIds: string[]): CenterState {
  const keep = Object.entries(state).filter(([id]) => spaceIds.includes(id));
  return keep.length === Object.keys(state).length ? state : Object.fromEntries(keep);
}

export interface Banner {
  console: Console;
  agent: AgentInfo;
  /** Whether it is the console on screen; otherwise the banner offers to open it. */
  active: boolean;
}

/** The "needs a decision" banner: a waiting agent of the space that is not the console on screen. The console on
 * screen already carries its own question bar, so its banner would repeat it (artboards 01/06). */
export function waitingBanner(space: Space | null, activeId: string | null, dismissed: ReadonlySet<string>): Banner | null {
  if (!space) return null;
  const waiting = space.consoles.filter((c) => c.agent?.state === "waiting" && !dismissed.has(c.id) && c.id !== activeId);
  const c = waiting[0];
  return c ? { console: c, agent: c.agent!, active: false } : null;
}

/** Dismissed banners stay hidden only while their agent keeps waiting. */
export function pruneDismissed(dismissed: ReadonlySet<string>, spaces: Space[]): Set<string> {
  const waiting = new Set(spaces.flatMap((s) => s.consoles.filter((c) => c.agent?.state === "waiting").map((c) => c.id)));
  return new Set([...dismissed].filter((id) => waiting.has(id)));
}
