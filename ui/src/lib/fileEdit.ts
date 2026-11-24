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
  if (!name) return "Name cannot be empty.";
  if (/[\u0000-\u001f]/.test(name)) return "Name cannot contain control characters.";
  if (name.includes("/") || name.includes("\\")) return "Name cannot contain / or \\.";
  if (name.includes(":")) return "Name cannot contain :.";
  if (/[<>"|?*]/.test(name)) return "Name cannot contain < > \" | ? *.";
  if (name.endsWith(".") || name.endsWith(" ")) return "Name cannot end with a dot or a space.";
  const stem = name.split(".")[0].trimEnd().toLowerCase();
  if (RESERVED.has(stem)) return "That name is reserved on Windows.";
  if (new TextEncoder().encode(name).length > 255) return "Name is too long.";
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

/** One draft per space and path, tagged with the mtime it was based on. */
export function draftKey(spaceId: string, path: string, base?: number): string {
  return `${DRAFT_PREFIX}${spaceId}:${path}@${base ?? "-"}`;
}

function draftKeysOf(storage: DraftStorage, spaceId: string, path: string): string[] {
  const prefix = draftKey(spaceId, path, undefined).slice(0, -1);
  const found: string[] = [];
  for (let i = 0; i < storage.length; i++) {
    const key = storage.key(i);
    if (key?.startsWith(prefix)) found.push(key);
  }
  return found;
}

/** Stores the text of an unsaved file, replacing any older draft of the same file. */
export function saveDraft(storage: DraftStorage, spaceId: string, path: string, base: number | undefined, text: string): void {
  for (const key of draftKeysOf(storage, spaceId, path)) storage.removeItem(key);
  try {
    storage.setItem(draftKey(spaceId, path, base), JSON.stringify({ text, modified: base }));
  } catch {
    // A full sessionStorage only costs the restore; the editor still holds the text.
  }
}

/** The draft of a file, or null when there is none (or what is stored cannot be read). */
export function loadDraft(storage: DraftStorage, spaceId: string, path: string): Draft | null {
  for (const key of draftKeysOf(storage, spaceId, path)) {
    let parsed: unknown;
    try {
      parsed = JSON.parse(storage.getItem(key) ?? "null");
    } catch {
      continue;
    }
    if (!parsed || typeof parsed !== "object" || typeof (parsed as Draft).text !== "string") continue;
    const draft = parsed as Draft;
    return { text: draft.text, modified: typeof draft.modified === "number" ? draft.modified : undefined };
  }
  return null;
}

/** Forgets the draft of a file: after a save, after the user drops it, or when it no longer applies. */
export function clearDraft(storage: DraftStorage, spaceId: string, path: string): void {
  for (const key of draftKeysOf(storage, spaceId, path)) storage.removeItem(key);
}

/** Whether the file changed on disk after the draft was based on it, so restoring must not overwrite what is there. */
export function draftIsStale(draft: Draft, modified?: number): boolean {
  return draft.modified === undefined || draft.modified !== modified;
}

/** The question before unsaved text is dropped by leaving the file; `name` says which file it is. */
export function unsavedMessage(name: string): Asked {
  return {
    title: "Discard changes?",
    message: `${name} has unsaved changes. They are lost if you leave now.`,
    confirm: "Discard",
    danger: true,
  };
}

/** The confirmation for a delete; a folder says how many entries go with it (null for a file). */
export function deleteMessage(name: string, entries: number | null): Asked {
  const tail = "This cannot be undone.";
  let message = tail;
  if (entries !== null) {
    if (entries === 0) message = `The folder is empty. ${tail}`;
    else if (entries >= 500) message = `At least ${entries} entries inside are deleted too. ${tail}`;
    else message = `Its ${entries} entr${entries === 1 ? "y" : "ies"} inside ${entries === 1 ? "is" : "are"} deleted too. ${tail}`;
  }
  return { title: `Delete ${name}?`, message, confirm: "Delete", danger: true };
}
