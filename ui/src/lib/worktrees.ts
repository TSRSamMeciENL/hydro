// Worktrees of one repository listed together in the desktop sidebar (Drawer.svelte, a lazy chunk). Kept out of
// sidebar.ts, which the first-load bundle carries. No value imports: the node tests import this file directly.
import type { Space } from "./api";

/** A repository's name from its shared git dir (`GitStatus.repo`): the folder holding `.git`, else the bare repo's
 * folder without its `.git` suffix. */
export function repoName(commonDir: string): string {
  const parts = commonDir.split(/[\\/]+/).filter(Boolean);
  const last = parts.pop() ?? "";
  if (last === ".git") return parts.pop() ?? last;
  return last.replace(/\.git$/, "") || last;
}

/** A row of the projects list: a project, or a repository whose worktrees are open as 2+ projects, listed by branch. */
export type ProjectEntry = { kind: "space"; space: Space } | { kind: "repo"; key: string; name: string; spaces: Space[] };

/** Groups the projects that are worktrees of one repository (same `GitStatus.repo`) where the first of them sits; a
 * repository with one open project, or a project whose repository is unknown (not git, not fetched yet, an older
 * daemon), stays a plain row. */
export function worktreeEntries(spaces: readonly Space[], repos: Readonly<Record<string, string | null | undefined>>): ProjectEntry[] {
  const count = new Map<string, number>();
  for (const s of spaces) {
    const r = repos[s.id];
    if (r) count.set(r, (count.get(r) ?? 0) + 1);
  }
  const entries: ProjectEntry[] = [];
  const groups = new Map<string, ProjectEntry & { kind: "repo" }>();
  for (const s of spaces) {
    const r = repos[s.id];
    if (!r || (count.get(r) ?? 0) < 2) {
      entries.push({ kind: "space", space: s });
      continue;
    }
    const g = groups.get(r);
    if (g) g.spaces.push(s);
    else {
      const repo = { kind: "repo" as const, key: r, name: repoName(r), spaces: [s] };
      groups.set(r, repo);
      entries.push(repo);
    }
  }
  return entries;
}
