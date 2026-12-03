// The write side of a space, for the editor and the tree's actions: one text file replaced atomically, and the
// create/mkdir/rename/delete operations. Lazy: only the viewer and the tree import it.
//
// It takes the daemon call as an argument (`api` bound to the token of the machine this panel talks to) instead of
// importing the client, so the wire shape is testable in `ui/tests` without a browser or a network.
import type { Revealed, TreeEntry } from "./api";

/** `api<T>` bound to one machine's token: `(method, path, body)` under `/api`. */
export type Call = <T>(method: string, path: string, body?: unknown) => Promise<T>;

/** What a save left on disk: the new size and the mtime the next save must send back. */
export interface FileWritten {
  path: string;
  size: number;
  modified: number;
}

/**
 * `PUT /spaces/{id}/file`. `modified` is the mtime the viewer was given: the daemon answers 409 `changed on disk`
 * (an `HttpError`) instead of overwriting a file someone else wrote.
 */
export async function writeFile(
  call: Call,
  spaceId: string,
  path: string,
  content: string,
  modified?: number,
): Promise<FileWritten> {
  const body = modified === undefined ? { path, content } : { path, content, modified };
  return call<FileWritten>("PUT", `/spaces/${spaceId}/file`, body);
}

/** One tree change; `POST /spaces/{id}/fs`. */
export type TreeOp =
  | { op: "create" | "mkdir" | "delete"; path: string; recursive?: boolean }
  | { op: "rename"; path: string; to: string };

/** The entry the operation left behind, or null for a delete. */
export async function fsOp(call: Call, spaceId: string, op: TreeOp): Promise<TreeEntry | null> {
  return (await call<TreeEntry | undefined>("POST", `/spaces/${spaceId}/fs`, op)) ?? null;
}

/**
 * How many entries a folder holds, so a delete can say what it takes away. Walks the listing itself (bounded: at
 * `limit` it stops and the message says "at least"), `list` being the `?all=1` tree of the daemon.
 */
export async function countEntries(
  list: (dir: string) => Promise<TreeEntry[]>,
  path: string,
  limit = 500,
): Promise<number> {
  let count = 0;
  const queue = [path];
  while (queue.length) {
    for (const entry of await list(queue.shift()!)) {
      if (++count >= limit) return limit;
      if (entry.dir) queue.push(entry.path);
    }
  }
  return count;
}

export function countTree(call: Call, spaceId: string, path: string, limit = 500): Promise<number> {
  return countEntries(
    (dir) => call<TreeEntry[]>("GET", `/spaces/${spaceId}/tree?all=1&path=${encodeURIComponent(dir)}`),
    path,
    limit,
  );
}

/**
 * Opens a space path in the file manager of the PC running that hydrod (S10, artboard 16): `POST
 * /spaces/{id}/reveal`. A folder opens itself, a file opens its folder with the file selected. Never called on a phone
 * (there is no Explorer of another PC there) and never on a daemon older than this route, which answers 404.
 */
export function revealInExplorer(call: Call, spaceId: string, path: string): Promise<Revealed> {
  return call<Revealed>("POST", `/spaces/${spaceId}/reveal`, { path });
}
