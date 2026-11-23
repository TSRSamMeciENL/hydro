// Downloads, uploads and list formatting: only the lazily loaded views use them, so they stay out of the first load.
import { credentials, isRemote, remote, Unauthorized, type TreeEntry } from "./api";
import { saveBlob } from "./saveFile";

/** "3h", "2d" — compact relative time for lists. */
export function ago(iso: string): string {
  const s = (Date.now() - Date.parse(iso)) / 1000;
  if (!Number.isFinite(s)) return "";
  if (s < 3600) return `${Math.max(1, Math.round(s / 60))}m`;
  if (s < 86400) return `${Math.round(s / 3600)}h`;
  if (s < 86400 * 60) return `${Math.round(s / 86400)}d`;
  return new Date(iso).toLocaleDateString();
}

/** A link to a file of this machine; a paired machine's key stays out of the URL (see `downloadClick`). */
export function downloadUrl(token: string, spaceId: string, path: string): string {
  const q = new URLSearchParams(isRemote(token) ? { path } : { path, token });
  return `${remote(token)}/api/spaces/${spaceId}/file?${q}`;
}

/**
 * Downloads from a paired machine go through fetch with its key in the header; this machine's links just work.
 * Resolves with what to tell the user when the Android app saved the file (`saveBlob`), else null; throws on failure.
 */
export async function downloadClick(e: MouseEvent, token: string, spaceId: string, path: string): Promise<string | null> {
  if (!isRemote(token)) return null;
  e.preventDefault();
  const res = await fetch(downloadUrl(token, spaceId, path), { headers: { Authorization: `Bearer ${token}` }, credentials: "omit" });
  if (!res.ok) throw new Error((await res.json().catch(() => null))?.error ?? res.statusText);
  return saveBlob(await res.blob(), path.split("/").pop() || "download", res.headers.get("content-type") ?? "");
}

export class Conflict extends Error {}

/** Uploads files into `dir`; throws Conflict when a name exists and overwrite is false. */
export async function upload(token: string, spaceId: string, dir: string, files: FileList | File[], overwrite: boolean) {
  const form = new FormData();
  for (const f of Array.from(files)) form.append("file", f, f.name);
  const q = new URLSearchParams({ path: dir });
  if (overwrite) q.set("overwrite", "1");
  const res = await fetch(`${remote(token)}/api/spaces/${spaceId}/upload?${q}`, {
    method: "POST",
    headers: { Authorization: `Bearer ${token}` },
    body: form,
    credentials: credentials(token),
  });
  if (res.status === 401) throw new Unauthorized("unauthorized");
  const body = await res.json().catch(() => ({ error: res.statusText }));
  if (res.status === 409) throw new Conflict(body.error);
  if (!res.ok) throw new Error(body.error ?? res.statusText);
  return body as TreeEntry[];
}

export function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB"];
  let n = bytes / 1024;
  let i = 0;
  while (n >= 1024 && i < units.length - 1) {
    n /= 1024;
    i++;
  }
  return `${n.toFixed(n < 10 ? 1 : 0)} ${units[i]}`;
}
