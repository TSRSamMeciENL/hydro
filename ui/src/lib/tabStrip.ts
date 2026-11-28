// The desktop centre's tab strip (artboards 06 and 08, states 15-17): what the lazy TabStrip and Breadcrumbs need
// beyond the tab state of tabs.ts, which the first load keeps.
import type { Console } from "./api";
import type { Asked } from "./ask";
import type { CenterFiles } from "./tabs";

export type StripTab = { console: string } | { file: string };

const baseName = (path: string) => path.slice(path.lastIndexOf("/") + 1);
const folderOf = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf("/")));
/** `name ?? title`, trimmed: the rule `consoleLabel` (consoleTabs.ts) keeps, repeated as a local because the node
 * tests import this file without value imports (ui-code.md) — the same way `baseName` is shared with tabs.ts. */
const consoleName = (c: Console) => c.name?.trim() || c.title;

/** One strip: the consoles first, then the files (the order arrow keys and the list of all tabs follow). */
export function stripOrder(consoles: string[], c: CenterFiles): StripTab[] {
  return [...consoles.map((id) => ({ console: id })), ...c.files.map((path) => ({ file: path }))];
}

/**
 * "Close others" and "Close to the right" of a file tab. Only file tabs close (closing a console ends it). When the
 * file on screen goes, the tab the menu was opened on takes its place; `dirty` are the closing tabs that hold unsaved
 * text, asked about once before anything closes.
 */
export function closeFiles(
  c: CenterFiles,
  scope: "others" | "right",
  target: string,
  dirty: ReadonlySet<string>,
): { files: CenterFiles; closing: string[]; dirty: string[] } {
  const at = c.files.indexOf(target);
  const closing = c.files.filter((p, i) => (scope === "others" ? p !== target : i > at));
  if (!closing.length) return { files: c, closing, dirty: [] };
  const files = c.files.filter((p) => !closing.includes(p));
  const file = c.file !== null && closing.includes(c.file) ? target : c.file;
  const preview = c.preview && files.includes(c.preview) ? c.preview : null;
  return { files: preview ? { files, file, preview } : { files, file }, closing, dirty: closing.filter((p) => dirty.has(p)) };
}

/**
 * The one question before closing tabs with unsaved text: for a single file the usual one (`one`, fileEdit's
 * `unsavedMessage`, passed in so this module stays free of the editor's), else one naming them all.
 */
export function discardQuestion(paths: string[], one: (name: string) => Asked): Asked {
  if (paths.length === 1) return one(baseName(paths[0]));
  return {
    title: "¿Descartar los cambios?",
    message: `${paths.length} archivos tienen cambios sin guardar: ${paths.map(baseName).join(", ")}. Se perderán si los cierras ahora.`,
    confirm: "Descartar",
    danger: true,
  };
}

/**
 * What closing `closing` asks, decided BEFORE anything closes: a Cancel must leave every tab where it was (the ✕ of a
 * dirty tab, a middle click, Delete/Ctrl+W, the menu's Close, Close others, Close to the right). `dirty` is the list it
 * asks about, `question` null when none of them holds unsaved text. Its drafts go once the editors have unmounted.
 */
export function closeQuestion(
  closing: string[],
  dirty: ReadonlySet<string>,
  one: (name: string) => Asked,
): { dirty: string[]; question: Asked | null } {
  const unsaved = closing.filter((p) => dirty.has(p));
  return { dirty: unsaved, question: unsaved.length ? discardQuestion(unsaved, one) : null };
}

export interface Crumb {
  kind: "machine" | "project" | "folder" | "file";
  label: string;
  /** The project-relative path of a folder or the file. */
  path?: string;
}

/** The breadcrumbs of a file tab; the machine only when its name is known. */
export function crumbParts(machine: string | undefined, project: string, path: string): Crumb[] {
  const parts = path.split("/");
  return [
    ...(machine ? [{ kind: "machine" as const, label: machine }] : []),
    { kind: "project", label: project },
    ...parts.map((label, i) => ({ kind: i === parts.length - 1 ? ("file" as const) : ("folder" as const), label, path: parts.slice(0, i + 1).join("/") })),
  ];
}

/** The folders the tree opens, top first, to show `path`. */
export function revealSteps(path: string): string[] {
  const parts = path.split("/").slice(0, -1);
  return parts.map((_, i) => parts.slice(0, i + 1).join("/"));
}

export interface Reveal { path: string; dir: boolean }

let pending: Reveal | null = null;
const listeners = new Set<(r: Reveal) => void>();

/** Asks the Files tree to show a file or folder; a tree that is not mounted yet gets it when it subscribes. */
export function askReveal(path: string, dir: boolean): void {
  pending = { path, dir };
  if (listeners.size) deliver();
}

/** The Files tree listens here; a request made before it mounted arrives at once, and each request arrives once. */
export function onReveal(fn: (r: Reveal) => void): () => void {
  listeners.add(fn);
  if (pending) deliver();
  return () => listeners.delete(fn);
}

function deliver() {
  const r = pending!;
  pending = null;
  for (const fn of listeners) fn(r);
}

/** A rename (`to` the new path) or a delete (`to` null) done in Files, for whoever holds tabs of those paths. */
export interface Moved { space: string; from: string; to: string | null }

const moves = new Set<(m: Moved) => void>();

/** Files announces what moved; tabs open at that moment follow (nothing is replayed to later listeners). */
export function announceMoved(m: Moved): void {
  for (const fn of moves) fn(m);
}

export function onMoved(fn: (m: Moved) => void): () => void {
  moves.add(fn);
  return () => moves.delete(fn);
}

/** The open paths a delete of `path` takes with it: itself and everything inside it, never a sibling sharing the prefix. */
export function pathsUnder(paths: string[], path: string): string[] {
  return paths.filter((p) => p === path || p.startsWith(`${path}/`));
}

/** Roving focus over `count` tabs: arrows wrap around, Home and End jump; null for any other key. */
export function rovingIndex(index: number, key: string, count: number): number | null {
  if (!count) return null;
  if (key === "ArrowRight") return (index + 1) % count;
  if (key === "ArrowLeft") return (index - 1 + count) % count;
  if (key === "Home") return 0;
  if (key === "End") return count - 1;
  return null;
}

/** A project file's full path, with the separator the project folder uses (Windows, WSL share or Linux). */
export function absolutePath(cwd: string, path: string): string {
  const sep = cwd.includes("\\") ? "\\" : "/";
  return `${cwd.replace(/[\\/]+$/, "")}${sep}${path.split("/").join(sep)}`;
}

export interface TabRow {
  tab: StripTab;
  label: string;
  /** A console's title (or "console"), a file's folder ("." at the project root). */
  detail: string;
  waiting: boolean;
  dirty: boolean;
  active: boolean;
}

/** The list of every tab behind the strip's ⌄ button. A console the user named shows that name; its automatic title
 * stays as the detail. */
export function listRows(consoles: Console[], activeConsole: string | null, c: CenterFiles, dirty: ReadonlySet<string>): TabRow[] {
  return [
    ...consoles.map((k) => ({
      tab: { console: k.id },
      label: k.name?.trim() || k.agent?.label || consoleName(k),
      detail: k.agent || k.name?.trim() ? k.title : "consola",      waiting: k.agent?.state === "waiting",
      dirty: false,
      active: c.file === null && k.id === activeConsole,
    })),
    ...c.files.map((path) => ({ tab: { file: path }, label: baseName(path), detail: folderOf(path) || ".", waiting: false, dirty: dirty.has(path), active: path === c.file })),
  ];
}

/** The rows whose name or folder holds the typed text, ignoring case and surrounding spaces. */
export function filterRows(rows: TabRow[], query: string): TabRow[] {
  const q = query.trim().toLowerCase();
  return q ? rows.filter((r) => `${r.label}\n${r.detail}`.toLowerCase().includes(q)) : rows;
}

/** A file tab's tooltip: the full path, and whether it is a preview or holds unsaved text. */
export function fileTabTitle(path: string, preview: boolean, dirty: boolean): string {
  if (dirty) return `${path} · cambios sin guardar`;
  return preview ? `${path} · vista previa: el siguiente clic en Archivos la reemplaza; haz doble clic o edita para conservarla` : path;
}
