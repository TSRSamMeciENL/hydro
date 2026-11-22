// The files explorer and viewer as plain data (design/hydro-material/06-desktop-files.html, 07-mobile-files.html):
// git marks per row, the visible tree, changed-line gutter marks and indent guides.
import type { ChangeKind, FileDiff, GitStatus, TreeEntry } from "./api";

/** mod: amber, new: green, del: red, conflict: red. */
export type Tone = "mod" | "new" | "del" | "conflict";
export interface GitMark { letter: string; tone: Tone }
/** Marks of changed files and the tone of every folder above them, keyed by path. */
export interface GitIndex { files: Map<string, GitMark>; dirs: Map<string, Tone> }

const MARKS: Record<ChangeKind, GitMark> = {
  modified: { letter: "M", tone: "mod" },
  type_changed: { letter: "M", tone: "mod" },
  renamed: { letter: "R", tone: "mod" },
  untracked: { letter: "U", tone: "new" },
  added: { letter: "A", tone: "new" },
  copied: { letter: "C", tone: "new" },
  deleted: { letter: "D", tone: "del" },
  conflicted: { letter: "!", tone: "conflict" },
};

export function gitMark(kind: ChangeKind): GitMark {
  return MARKS[kind] ?? MARKS.modified;
}

/** Folders are green only while everything changed inside them is new. */
export function indexStatus(status: GitStatus | null): GitIndex {
  const git: GitIndex = { files: new Map(), dirs: new Map() };
  for (const f of status?.files ?? []) {
    const mark = gitMark(f.kind);
    git.files.set(f.path, mark);
    const tone: Tone = mark.tone === "new" ? "new" : "mod";
    for (let i = f.path.lastIndexOf("/"); i > 0; i = f.path.lastIndexOf("/", i - 1)) {
      const dir = f.path.slice(0, i);
      if (git.dirs.get(dir) !== "mod") git.dirs.set(dir, tone);
    }
  }
  return git;
}

/** Entries that only the listing with ignored files (`?all=1`) shows. */
export function ignoredPaths(all: TreeEntry[], visible: TreeEntry[]): string[] {
  const shown = new Set(visible.map((e) => e.path));
  return all.filter((e) => !shown.has(e.path)).map((e) => e.path);
}

export interface Row { entry: TreeEntry; depth: number; ignored: boolean; expanded: boolean }

/**
 * The rows on screen, depth first. With a filter, only loaded entries whose name contains it (any case) and the
 * folders leading to them are kept, and those folders are shown open.
 */
export function treeRows(
  children: Record<string, TreeEntry[]>,
  expanded: Record<string, boolean>,
  filter: string,
  ignored: ReadonlySet<string>,
): Row[] {
  const q = filter.trim().toLowerCase();
  const hits = new Map<string, boolean>();
  const hasHit = (e: TreeEntry): boolean => {
    let hit = hits.get(e.path);
    if (hit === undefined) {
      hit = e.name.toLowerCase().includes(q) || (e.dir && (children[e.path] ?? []).some(hasHit));
      hits.set(e.path, hit);
    }
    return hit;
  };
  const rows: Row[] = [];
  const walk = (dir: string, depth: number, parentIgnored: boolean) => {
    for (const entry of children[dir] ?? []) {
      if (q && !hasHit(entry)) continue;
      const isIgnored = parentIgnored || ignored.has(entry.path);
      const below = entry.dir && (children[entry.path] ?? []).some((c) => !q || hasHit(c));
      const open = entry.dir && (q ? below : !!expanded[entry.path]);
      rows.push({ entry, depth, ignored: isIgnored, expanded: open });
      if (open) walk(entry.path, depth + 1, isIgnored);
    }
  };
  walk("", 0, false);
  return rows;
}

export interface RowStatus { tone: Tone | "ign" | null; letter: string | null; dot: boolean }

export function rowStatus(row: Row, git: GitIndex): RowStatus {
  if (row.ignored) return { tone: "ign", letter: null, dot: false };
  if (row.entry.dir) {
    const tone = git.dirs.get(row.entry.path) ?? null;
    return { tone, letter: null, dot: tone !== null };
  }
  const mark = git.files.get(row.entry.path);
  return { tone: mark?.tone ?? null, letter: mark?.letter ?? null, dot: false };
}

/** add: new line, mod: line that replaces removed ones, del: lines were removed just above it. */
export type LineMark = "add" | "mod" | "del";

/** Gutter marks by line number of the current file, from its worktree diff. */
export function gutterMarks(file: FileDiff | null | undefined): Map<number, LineMark> {
  const marks = new Map<number, LineMark>();
  for (const hunk of file?.hunks ?? []) {
    const lines = hunk.lines.filter((l) => l.kind !== "no_newline");
    let lastNew = hunk.new_start;
    for (let i = 0; i < lines.length; ) {
      if (lines[i].kind === "context") {
        lastNew = lines[i].new ?? lastNew;
        i++;
        continue;
      }
      let removed = 0;
      const added: number[] = [];
      for (; i < lines.length && lines[i].kind !== "context"; i++) {
        if (lines[i].kind === "del") removed++;
        else if (lines[i].new !== null) added.push(lines[i].new!);
      }
      added.forEach((n, k) => marks.set(n, k < removed ? "mod" : "add"));
      if (added.length) lastNew = added[added.length - 1];
      else if (removed) {
        const next = lines.slice(i).find((l) => l.new !== null)?.new ?? lastNew;
        if (!marks.has(next)) marks.set(next, "del");
      }
    }
  }
  return marks;
}

/**
 * Indent guide levels per line: the unit is a tab (`tabSize` columns) or the smallest space indent; blank lines
 * take the lower level of the lines around them so guides run through them.
 */
export function indentLevels(lines: string[], tabSize = 4): { unit: number; levels: number[] } {
  const widths = lines.map((line) => {
    if (!line.trim()) return null;
    let w = 0;
    for (const ch of line) {
      if (ch === " ") w++;
      else if (ch === "\t") w += tabSize - (w % tabSize);
      else break;
    }
    return w;
  });
  const tabs = lines.some((l) => l.startsWith("\t"));
  const steps = widths.filter((w): w is number => !!w);
  const unit = tabs ? tabSize : Math.max(2, Math.min(8, steps.length ? Math.min(...steps) : tabSize));
  const levels = widths.map((w) => (w === null ? null : Math.floor(w / unit)));
  const filled = levels.map((lv, i) => {
    if (lv !== null) return lv;
    const before = levels.slice(0, i).reverse().find((x) => x !== null) ?? 0;
    const after = levels.slice(i + 1).find((x) => x !== null) ?? 0;
    return Math.min(before, after);
  });
  return { unit, levels: filled };
}

export const isMarkdown = (path: string) => /\.(md|markdown)$/i.test(path);

export type MarkdownMode = "code" | "preview";

/** Markdown files open rendered on phones and as code on desktop, until a choice is kept on this device. */
export function markdownMode(stored: string | null, phone: boolean): MarkdownMode {
  return stored === "code" || stored === "preview" ? stored : phone ? "preview" : "code";
}
