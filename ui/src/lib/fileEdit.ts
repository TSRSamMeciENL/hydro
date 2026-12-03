// The editor's and the tree's pure helpers: names the daemon accepts, relative paths, what counts as an unsaved
// change, and the newlines a file already had. Kept out of the first load: the viewer and the tree are lazy.
import type { Asked } from "./ask";

/** Windows device names, refused with or without an extension: `nul.txt` is the null device. */
const RESERVED = new Set([
  "con",
  "prn",
  "aux",
  "nul",
  ...Array.from({ length: 9 }, (_, i) => `com${i + 1}`),
  ...Array.from({ length: 9 }, (_, i) => `lpt${i + 1}`),
]);

/**
 * Why a new name would be refused, or null when the daemon accepts it: the same rules it applies (see
 * `valid_upload_name` in `crates/hydrod/src/files.rs`), so the answer arrives before a request is sent.
 */
export function validName(name: string): string | null {
  if (!name) return "El nombre no puede estar vacío.";
  if (/[\u0000-\u001f]/.test(name)) return "El nombre no puede tener caracteres de control.";
  if (name.includes("/") || name.includes("\\")) return "El nombre no puede contener / ni \\.";
  if (name.includes(":")) return "El nombre no puede contener :.";
  if (/[<>"|?*]/.test(name)) return "El nombre no puede contener < > \" | ? *.";
  if (name.endsWith(".") || name.endsWith(" ")) return "El nombre no puede acabar en punto ni en espacio.";
  const stem = name.split(".")[0].trimEnd().toLowerCase();
  if (RESERVED.has(stem)) return "Ese nombre está reservado en Windows.";
  if (new TextEncoder().encode(name).length > 255) return "El nombre es demasiado largo.";
  return null;
}

/** A space-relative path with `/` separators, as the daemon wants it: no leading or doubled slash. */
export function joinPath(dir: string, name: string): string {
  const base = dir.replace(/\/+$/, "");
  return base ? `${base}/${name}` : name;
}

export function parentPath(path: string): string {
  const at = path.lastIndexOf("/");
  return at > 0 ? path.slice(0, at) : "";
}

export function baseName(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}

/** The text a `<textarea>` can hold: a textarea normalizes every newline to LF. */
export function forEdit(raw: string): string {
  return raw.replace(/\r\n/g, "\n");
}

/** What to send back: the newlines the file mostly had, so opening a Windows file never rewrites it and a stray
 * CRLF in an LF file does not convert the rest. */
export function forSave(original: string, edited: string): string {
  const lf = edited.replace(/\r\n/g, "\n");
  const crlf = (original.match(/\r\n/g) ?? []).length;
  const loneLf = (original.match(/(?<!\r)\n/g) ?? []).length;
  return crlf > loneLf ? lf.replace(/\n/g, "\r\n") : lf;
}

export function isDirty(original: string, edited: string): boolean {
  return forEdit(original) !== forEdit(edited);
}

/**
 * Unsaved text outlives the component that holds it. Leaving the editor (a phone tab switch, a console tab, a space
 * switch, a closed center tab) unmounts it, and no guard in the app shell can ask first, so the draft lives in
 * `sessionStorage` instead: it is restored the next time that file is opened, never lost.
 */
export interface Draft {
  /** The editor's text, newlines already normalized to LF (what a `<textarea>` holds). */
  text: string;
  /** The mtime of the file the draft was based on; a save sends it, so a file changed since conflicts instead. */
  modified?: number;
}

/** What a draft needs of `sessionStorage`, so the helpers are testable without a browser. */
export interface DraftStorage {
  readonly length: number;
  key(index: number): string | null;
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

const DRAFT_PREFIX = "hydro.draft:";

/** One exact key per space and path (a JSON pair, so no file name can collide with another's key). */
export function draftKey(spaceId: string, path: string): string {
  return `${DRAFT_PREFIX}${JSON.stringify([spaceId, path])}`;
}

/** Stores the text of an unsaved file with the mtime it was based on, replacing its older draft only once the new one is stored. */
export function saveDraft(storage: DraftStorage, spaceId: string, path: string, base: number | undefined, text: string): void {
  try {
    storage.setItem(draftKey(spaceId, path), JSON.stringify({ text, modified: base }));
  } catch {
    // A full sessionStorage only costs the restore (the older draft stays); the editor still holds the text.
  }
}

/** The draft of a file, or null when there is none (or what is stored cannot be read). */
export function loadDraft(storage: DraftStorage, spaceId: string, path: string): Draft | null {
  let parsed: unknown;
  try {
    parsed = JSON.parse(storage.getItem(draftKey(spaceId, path)) ?? "null");
  } catch {
    return null;
  }
  if (!parsed || typeof parsed !== "object" || typeof (parsed as Draft).text !== "string") return null;
  const draft = parsed as Draft;
  return { text: draft.text, modified: typeof draft.modified === "number" ? draft.modified : undefined };
}

/** Forgets the draft of a file: after a save, after the user drops it, or when it no longer applies. */
export function clearDraft(storage: DraftStorage, spaceId: string, path: string): void {
  storage.removeItem(draftKey(spaceId, path));
}

/** The space and path of a draft key, or null for any other key (another setting, an old-format draft). */
function draftOf(key: string): [string, string] | null {
  if (!key.startsWith(DRAFT_PREFIX)) return null;
  try {
    const pair: unknown = JSON.parse(key.slice(DRAFT_PREFIX.length));
    return Array.isArray(pair) && pair.length === 2 && pair.every((p) => typeof p === "string") ? (pair as [string, string]) : null;
  } catch {
    return null;
  }
}

/** `path` itself or a path inside it (`a/x` is in `a`, `ab` is not): explorer's `movedPath` rule, kept here so this
 * module has no runtime import. */
const within = (path: string, base: string) => path === base || path.startsWith(`${base}/`);

/** The drafts of `path` and of everything under it when it is a folder, as `[key, path]`. */
function draftsUnder(storage: DraftStorage, spaceId: string, path: string): [string, string][] {
  const found: [string, string][] = [];
  for (let i = 0; i < storage.length; i++) {
    const key = storage.key(i);
    const of = key === null ? null : draftOf(key);
    if (of && of[0] === spaceId && within(of[1], path)) found.push([key!, of[1]]);
  }
  return found;
}

/**
 * After a rename the unsaved text follows the file: each draft of `from` (or under it) is stored again under its new
 * path, text and base mtime unchanged (a rename keeps the mtime, so the restore is not a conflict). Returns how many.
 */
export function moveDrafts(storage: DraftStorage, spaceId: string, from: string, to: string): number {
  const found = draftsUnder(storage, spaceId, from);
  for (const [key, path] of found) {
    const value = storage.getItem(key);
    if (value === null) continue;
    try {
      storage.setItem(draftKey(spaceId, `${to}${path.slice(from.length)}`), value);
    } catch {
      // A full storage keeps the draft where it was rather than losing it.
      continue;
    }
    storage.removeItem(key);
  }
  return found.length;
}

/** After a confirmed delete the drafts of the file, or of everything in the folder, go with it. Returns how many. */
export function dropDrafts(storage: DraftStorage, spaceId: string, path: string): number {
  const found = draftsUnder(storage, spaceId, path);
  for (const [key] of found) storage.removeItem(key);
  return found.length;
}

/** Whether the file changed on disk after the draft was based on it, so restoring must not overwrite what is there. */
export function draftIsStale(draft: Draft, modified?: number): boolean {
  return draft.modified === undefined || draft.modified !== modified;
}

/** The question before unsaved text is dropped by leaving the file; `name` says which file it is. */
export function unsavedMessage(name: string): Asked {
  return {
    title: "¿Descartar los cambios?",
    message: `${name} tiene cambios sin guardar. Se pierden si sales ahora.`,
    confirm: "Descartar",
    danger: true,
  };
}

/** The confirmation for a delete; a folder says how many entries go with it (null for a file). */
export function deleteMessage(name: string, entries: number | null): Asked {
  const tail = "Esto no se puede deshacer.";
  let message = tail;
  if (entries !== null) {
    if (entries === 0) message = `La carpeta está vacía. ${tail}`;
    else if (entries >= 500) message = `Se eliminan también al menos ${entries} elementos de dentro. ${tail}`;
    else message = `Se elimina${entries === 1 ? "" : "n"} también ${entries} elemento${entries === 1 ? "" : "s"} de dentro. ${tail}`;
  }
  return { title: `¿Eliminar ${name}?`, message, confirm: "Eliminar", danger: true };
}
