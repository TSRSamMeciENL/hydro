// The files explorer and viewer as plain data (design/hydro-material/06-desktop-files.html, 07-mobile-files.html):
// git marks per row, the visible tree, changed-line gutter marks and indent guides.
import type { ChangeKind, FileDiff, GitStatus, TreeEntry } from "./api";
import type { CenterFiles } from "./tabs";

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

/** `deleted`: a file git reports deleted, shown struck through with its D (artboard 07); it is not on disk. */
export interface Row { entry: TreeEntry; depth: number; ignored: boolean; expanded: boolean; deleted?: true }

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

/** The daemon's listing order: folders first, then names ignoring case. */
const byName = (a: string, b: string) => {
  const x = a.toLowerCase();
  const y = b.toLowerCase();
  return x < y ? -1 : x > y ? 1 : 0;
};

/**
 * Adds a row for each `deleted` file (git status) whose folder is on screen: the root, or a folder row that is open
 * and whose listing is loaded. A path the tree lists already is never added again; with a filter only matching
 * names are. The rows are the same array when nothing is added.
 */
export function withDeleted(rows: Row[], deleted: Iterable<string>, children: Record<string, TreeEntry[] | undefined>, filter = ""): Row[] {
  const q = filter.trim().toLowerCase();
  const have = new Set(rows.map((r) => r.entry.path));
  let out = rows;
  for (const path of [...new Set(deleted)].sort(byName)) {
    const name = path.slice(path.lastIndexOf("/") + 1);
    const dir = path.slice(0, Math.max(0, path.lastIndexOf("/")));
    if (have.has(path) || !children[dir] || (q && !name.toLowerCase().includes(q))) continue;
    const at = dir ? out.findIndex((r) => r.entry.path === dir) : -1;
    if (dir && (at < 0 || !out[at].expanded)) continue;
    const depth = dir ? out[at].depth + 1 : 0;
    // Its folder's rows run until one is no deeper than the folder; it goes before the first file named after it.
    let i = at + 1;
    for (; i < out.length && out[i].depth >= depth; i++) {
      const r = out[i];
      if (r.depth === depth && !r.entry.dir && byName(r.entry.name, name) > 0) break;
    }
    const ghost: Row = { entry: { name, path, dir: false, size: 0 }, depth, ignored: false, expanded: false, deleted: true };
    out = [...out.slice(0, i), ghost, ...out.slice(i)];
    have.add(path);
  }
  return out;
}

/** Where `path` is after `from` was renamed to `to`: itself, or a path inside a renamed folder; null when untouched. */
export function movedPath(path: string, from: string, to: string): string | null {
  if (path === from) return to;
  return path.startsWith(`${from}/`) ? `${to}${path.slice(from.length)}` : null;
}

/** A list of open paths after a rename, in the same order; a path already open at the new place is not doubled. */
export function movePaths(paths: string[], from: string, to: string): string[] {
  return [...new Set(paths.map((p) => movedPath(p, from, to) ?? p))];
}

/** The centre's file tabs after a rename (the list, the file on screen, the preview); the same object if none moved. */
export function moveCenterFiles(c: CenterFiles, from: string, to: string): CenterFiles {
  if (!c.files.some((p) => movedPath(p, from, to) !== null)) return c;
  const files = movePaths(c.files, from, to);
  const file = c.file === null ? null : (movedPath(c.file, from, to) ?? c.file);
  const preview = c.preview && (movedPath(c.preview, from, to) ?? c.preview);
  return preview && files.includes(preview) ? { files, file, preview } : { files, file };
}

/** The part of a name a rename selects: a file's name without its last extension; a folder or a dotfile, all. */
export function nameRange(name: string, dir: boolean): [number, number] {
  const dot = name.lastIndexOf(".");
  return [0, dir || dot <= 0 ? name.length : dot];
}

/** The row to focus once `deleted` (and, for a folder, its rows) left the tree: the next one, else the one above. */
export function focusAfterDelete(paths: string[], deleted: string): string | null {
  const at = paths.indexOf(deleted);
  if (at < 0) return null;
  const next = paths.slice(at + 1).find((p) => movedPath(p, deleted, deleted) === null);
  return next ?? paths[at - 1] ?? null;
}

export type TreeAction = "rename" | "delete" | "menu";

type Keys = Pick<KeyboardEvent, "key" | "shiftKey" | "ctrlKey" | "altKey" | "metaKey">;

/** A tree row's keys (as in VS Code): F2 renames, Delete deletes, Shift+F10 or the menu key opens its actions. */
export function treeKey({ key, shiftKey, ctrlKey, altKey, metaKey }: Keys): TreeAction | null {
  if (ctrlKey || altKey || metaKey) return null;
  if (key === "F2" && !shiftKey) return "rename";
  if (key === "Delete" && !shiftKey) return "delete";
  if (key === "ContextMenu" || (key === "F10" && shiftKey)) return "menu";
  return null;
}

/** Shift+Alt+R on a row: open its folder in the file manager of the PC running that hydrod (S10, artboard 16). */
export function revealKey({ key, shiftKey, ctrlKey, altKey, metaKey }: Keys): boolean {
  return shiftKey && altKey && !ctrlKey && !metaKey && key.toLowerCase() === "r";
}

/**
 * The row's file-manager action: a folder opens itself, a file opens its folder with the file selected. `machine` is
 * the PC running that hydrod when this client is not on it, so the menu says where it opens ("Abrir en laptop-perseo");
 * null on that PC itself.
 */
export function revealItem(dir: boolean, machine: string | null): { label: string; hint: string } {
  return { label: `${dir ? "Abrir" : "Mostrar"} en ${machine || "el Explorador"}`, hint: "Shift Alt R" };
}

/** The action never shows on a phone: there is no Explorer of another PC to open there (S10). */
export function showsReveal(phone: boolean): boolean {
  return !phone;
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
