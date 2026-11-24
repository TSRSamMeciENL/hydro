// The Windows-or-WSL choice for a new console. Imports nothing at runtime (its own chunk would cost first-load
// bytes in the preload map; the node tests import it too).
import type { CreateConsole, Space } from "./api";

/** One distro from `GET /api/wsl/distros`. */
export interface WslDistro {
  name: string;
  default: boolean;
}

type Api = <T>(token: string, method: string, path: string) => Promise<T>;

const known = new Map<string, WslDistro[]>();

/** The machine's distros, asked once per key; a daemon without the route (404) or any failure means none. */
export async function distros(token: string, api: Api): Promise<WslDistro[]> {
  const kept = known.get(token);
  if (kept) return kept;
  try {
    const list = await api<WslDistro[]>(token, "GET", "/wsl/distros");
    if (!Array.isArray(list)) return [];
    known.set(token, list);
    return list;
  } catch {
    return [];
  }
}

/**
 * The body of `POST /spaces/{id}/consoles`. Only a Windows space on a machine with WSL asks (`choose`, given the
 * default distro); WSL spaces always get WSL consoles. Null when the user cancels.
 */
export async function consoleBody(
  space: Space,
  list: WslDistro[],
  choose: (distro: string) => Promise<"windows" | "wsl" | null>,
): Promise<CreateConsole | null> {
  if (space.wsl || !list.length) return {};
  const pick = await choose((list.find((d) => d.default) ?? list[0]).name);
  return pick === "wsl" ? { wsl: true } : pick ? {} : null;
}
