// The device's default console kind and the menu a client shows on its new-console button (`GET /api/shells`).
// Imports nothing at runtime: the node tests import it, and ConsoleMenu.svelte (mounted by consoleKind.ts) draws it.
import type { CreateConsole, Shell } from "./api";

/** The bit of `localStorage` this module uses, so a test can pass a plain object. */
export interface Store {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

type Api = <T>(token: string, method: string, path: string) => Promise<T>;

/** What the new-console menu answered: the kind to start, and whether it also becomes this device's default (`null`
 * when the user closed it). */
export type Picked = { shell: Shell; setDefault: boolean } | null;

/** One machine's kinds, asked once per key. */
const known = new Map<string, Shell[]>();

/**
 * The console kinds `machine` offers, asked once per key. `null` when the daemon has no such route (one older than
 * this feature: 404) or the answer is unusable, so the client offers today's Windows/WSL choice instead. A failure is
 * not kept, so the menu asks again next time.
 */
export async function machineShells(token: string, api: Api): Promise<Shell[] | null> {
  const kept = known.get(token);
  if (kept) return kept;
  try {
    const list = await api<Shell[]>(token, "GET", "/shells");
    if (!Array.isArray(list) || !list.length) return null;
    const usable = list.filter((s) => s && typeof s.id === "string" && typeof s.label === "string");
    if (!usable.length) return null;
    known.set(token, usable);
    return usable;
  } catch {
    return null;
  }
}

/** Forgets a machine's kinds (its install changed, or a test needs a second answer). */
export function forgetShells(token: string) {
  known.delete(token);
}

/** What the menu offers a daemon older than `GET /api/shells`: today's two options — the Windows console (the
 * daemon's own default shell) and, on a machine with WSL, the WSL console of `distro`. */
export function todayKinds(distro: string | null): Shell[] {
  const kinds: Shell[] = [{ id: "powershell", label: "Consola de Windows" }];
  if (distro) kinds.push({ id: "wsl", label: `Consola WSL (${distro})`, wsl: true });
  return kinds;
}

/** Where a device keeps its default kind: one per machine, so every PC and browser remembers its own. */
export const defaultKey = (machine: string): string => `hydro.shellDefault.${machine}`;

/** The id this device saved for `machine`, if it ever chose one. */
export function savedDefault(store: Store, machine: string): string | null {
  const id = store.getItem(defaultKey(machine));
  return id && id.trim() ? id : null;
}

/** Remembers `id` as this device's default kind for `machine`; `null` forgets it, back to today's behaviour. */
export function saveDefault(store: Store, machine: string, id: string | null): void {
  if (id) store.setItem(defaultKey(machine), id);
  else store.removeItem(defaultKey(machine));
}

/**
 * The kind the menu shows as this device's default: the one saved for this machine while the machine still offers it.
 * `null` when none was chosen, or when the chosen one is gone (a Git Bash that was uninstalled): nothing is checked.
 */
export function defaultShell(shells: Shell[], saved: string | null): Shell | null {
  return saved ? shells.find((s) => s.id === saved) ?? null : null;
}

/** One row of Settings' "Default console" choice (S8): a console kind, or `id: null` for the Windows default of S6. */
export interface DefaultChoice {
  /** The kind's own id, or `null` for "None": nothing saved, so the machine's Windows default console opens. */
  id: string | null;
  label: string;
}

/**
 * Settings' "Default console" choice with its current selection: "None" (the Windows default of S6) first, then every
 * kind the machine offers, in the daemon's own order and with its own labels. `selected` is the row to check, the same
 * one the new-console menu marks `default`; a saved kind the machine no longer offers leaves `selected` on "None".
 */
export function defaultConsoleChoices(shells: readonly Shell[], saved: string | null): { items: DefaultChoice[]; selected: string | null } {
  const items: DefaultChoice[] = [{ id: null, label: "Consola predeterminada de Windows" }, ...shells.map((s) => ({ id: s.id, label: s.label }))];
  return { items, selected: defaultShell([...shells], saved)?.id ?? null };
}

/**
 * Applies a choice of Settings' "Default console" row: this device's default for `machine`, the very key the
 * new-console menu reads and writes, so both stay in sync. `null` forgets it, back to the Windows default of S6.
 */
export function chooseDefault(store: Store, machine: string, id: string | null): void {
  saveDefault(store, machine, id);
}

/**
 * The kinds a machine offers, and today's two kinds when its daemon has no `GET /api/shells` (404, one older than this
 * feature): the Windows console plus, on a machine with WSL, the default distro's. `listDistros` is the caller's
 * `distros` from wslConsole, passed in so this module runs without importing anything (the node tests import it).
 */
export async function shellsOrToday(
  token: string,
  api: Api,
  listDistros: (token: string, api: Api) => Promise<{ name: string; default: boolean }[]>,
): Promise<Shell[]> {
  const kinds = await machineShells(token, api);
  if (kinds) return kinds;
  const list = await listDistros(token, api);
  return todayKinds(list.length ? (list.find((d) => d.default) ?? list[0]).name : null);
}

/**
 * The kind a plain left click on the new-console "+" opens (S6, L7): this device's saved default while the machine
 * offers it, and otherwise the machine's Windows default console at once — never the Windows/WSL question. `shells`
 * is `null` on a daemon without `GET /api/shells`, and the Windows console opens then too.
 */
export function clickShell(shells: Shell[] | null, saved: string | null): Shell {
  return (shells && defaultShell(shells, saved)) || windowsShell(shells);
}

/**
 * The machine's Windows default console: the first kind the daemon lists (it puts its own default first), a kind that
 * is not a WSL distro. On a daemon without the route, today's Windows console, whose body `{}` starts the daemon's
 * default shell.
 */
function windowsShell(shells: Shell[] | null): Shell {
  return shells?.find((s) => !s.wsl && typeof s.id === "string") ?? todayKinds(null)[0];
}

/** The body that starts `shell`: its own command, or the `{wsl: true}` body WSL consoles always took. */
export function consoleBody(shell: Shell): CreateConsole {
  return shell.wsl ? { wsl: true } : shell.command?.length ? { command: shell.command } : {};
}
