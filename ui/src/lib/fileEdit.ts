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
