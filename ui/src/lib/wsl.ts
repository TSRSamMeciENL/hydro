// WSL distros as roots of the project picker. Imports nothing at runtime, so the node tests can import it.
import type { DirListing } from "./api";

/** A root of the folder picker: a drive (`C:\`) or a distro (`\\wsl.localhost\<distro>`), named or not. */
export type DirRoot = string | NonNullable<DirListing["named_roots"]>[number];

/** The distro of a path in the Linux filesystem (`\\wsl.localhost\<d>\…`, `\\wsl$\<d>\…`, either slash); else null. */
export function wslDistro(path: string): string | null {
  return /^[\\/]{2}wsl(?:\.localhost|\$)[\\/]([^\\/]+)/i.exec(path)?.[1] ?? null;
}

/** How the picker lists a root: distros read `<distro> (WSL)`. */
export function rootEntry(root: DirRoot): { name: string; path: string; wsl: boolean } {
  const path = typeof root === "string" ? root : root.path;
  const distro = wslDistro(path);
  return { name: typeof root === "string" ? (distro ? `${distro} (WSL)` : root) : root.name, path, wsl: !!distro };
}

/** The picker's roots: the daemon's names when it sends them, else names made from the paths (older daemons). */
export const pickerRoots = (listing: Pick<DirListing, "roots" | "named_roots">) => ((listing.named_roots ?? listing.roots) as DirRoot[]).map(rootEntry);
