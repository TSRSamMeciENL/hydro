// The Files panel's filter over the whole project (S5): not only the folders the tree has loaded, but every file of the
// same listing quick open uses (`GET /spaces/{id}/files`), with the folders taken from the paths. A filter matching
// only what happened to be loaded missed the files of a folder nobody had opened yet.

/** A row of the search: a file, or a folder taken from the folders of the listing's paths. */
export interface Hit {
  path: string;
  name: string;
  /** The folder above it, "" at the project root. */
  folder: string;
  dir: boolean;
}

/** What a filter found: the rows to draw (capped), how many matched in all, and whether the cap cut it. */
export interface Found {
  rows: Hit[];
  files: number;
  folders: number;
  more: boolean;
}

/** Rows drawn at once: a filter that matches thousands of files would only slow the panel down. */
export const MAX_HITS = 200;

/** The row of `path`; its name and the folder above it come from the path. */
function hitOf(path: string, dir: boolean): Hit {
  const i = path.lastIndexOf("/");
  return { path, name: path.slice(i + 1), folder: i > 0 ? path.slice(0, i) : "", dir };
}

/** Folders before files, then by name ignoring case, then by path: the daemon's own listing order, one level down. */
function order(a: Hit, b: Hit): number {
  if (a.dir !== b.dir) return a.dir ? -1 : 1;
  const x = a.name.toLowerCase();
  const y = b.name.toLowerCase();
  return x < y ? -1 : x > y ? 1 : a.path < b.path ? -1 : a.path > b.path ? 1 : 0;
}

/** The folders above `path`, outermost first: `a/b/c.ts` holds `a` and `a/b`. */
export function foldersOf(path: string): string[] {
  const out: string[] = [];
  for (let at = path.indexOf("/"); at > 0; at = path.indexOf("/", at + 1)) out.push(path.slice(0, at));
  return out;
}

/**
 * The files and folders whose name contains `query`, any case, searched over a whole listing: `routes/web.php` is found
 * whether or not its folder was ever opened. Folders come from the path prefixes, so each is a row once. An empty query
 * finds nothing, which is how the panel knows to keep its tree as it is.
 */
export function searchFiles(files: string[], query: string, limit = MAX_HITS): Found {
  const q = query.trim().toLowerCase();
  if (!q) return { rows: [], files: 0, folders: 0, more: false };
  const dirs = new Map<string, Hit>();
  const matched: Hit[] = [];
  for (const path of files) {
    for (const dir of foldersOf(path)) if (!dirs.has(dir)) dirs.set(dir, hitOf(dir, true));
    const file = hitOf(path, false);
    if (file.name.toLowerCase().includes(q)) matched.push(file);
  }
  const folders = [...dirs.values()].filter((d) => d.name.toLowerCase().includes(q)).sort(order);
  matched.sort(order);
  const rows = [...folders, ...matched];
  return { rows: rows.slice(0, limit), files: matched.length, folders: folders.length, more: rows.length > limit };
}
