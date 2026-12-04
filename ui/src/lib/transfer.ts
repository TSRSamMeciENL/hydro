// Downloads, uploads and list formatting: only the lazily loaded views use them, so they stay out of the first load.
import { credentials, isRemote, remote, Unauthorized, type TreeEntry } from "./api";
import { filesBridge, saveBlob, saveToDevice } from "./saveFile";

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

// ── phone download progress (hydro-floating S11, artboard 17 screens 1-3) ────────────────────────────────────────

const MiB = 1024 * 1024;

/** How far a transfer is, as the progressbar's aria-valuenow: whole, clamped, 0 while the total is unknown. */
export function downloadPercent(done: number, total: number | null): number {
  if (total === null || !Number.isFinite(total) || total <= 0) return 0;
  return Math.max(0, Math.min(100, Math.round((done / total) * 100)));
}

/** The MB reading of a size, with a Spanish decimal comma and no unit: "48,6". */
function megabytes(bytes: number): string {
  return (Math.max(0, bytes) / MiB).toFixed(1).replace(".", ",");
}

/** A size in MB with a Spanish decimal comma: "48,6 MB". The card always reads MB, as artboard 17 does. */
export function amount(bytes: number): string {
  return `${megabytes(bytes)} MB`;
}

/** A transfer speed in MB per second: "4,2 MB/s". */
export function rate(bytesPerSecond: number): string {
  return `${amount(bytesPerSecond)}/s`;
}

/** The line under the file name: "31,1 de 48,6 MB · 4,2 MB/s", without the speed until it is known. */
export function progressLabel(done: number, total: number | null, bytesPerSecond: number | null): string {
  const bytes = total !== null && total > 0 ? `${megabytes(done)} de ${amount(total)}` : amount(done);
  return bytesPerSecond === null ? bytes : `${bytes} · ${rate(bytesPerSecond)}`;
}

/** The folder the Android app saved into, in the UI's Spanish: its MediaStore folder is still called "Downloads". */
export function folderLabel(folder: string): string {
  return folder === "Downloads" ? "Descargas" : folder;
}

/** One progress reading: bytes written, the total when the machine sent a Content-Length, and the speed so far. */
export interface Transfer {
  done: number;
  total: number | null;
  bps: number | null;
}

/** What the phone's card shows for one download; `id` tells the readings of one download from another's. */
export interface TransferCard {
  id: number;
  name: string;
  done: number;
  total: number | null;
  bps: number | null;
  phase: "running" | "done" | "failed";
  folder: string | null;
  error: string | null;
  /** The app's bridge is there: only then can "Abrir" and "Ver en Descargas" do anything. */
  canopen: boolean;
}

/** A download that just started, before its first chunk. */
export function newTransfer(id: number, name: string, canopen: boolean): TransferCard {
  return { id, name, done: 0, total: null, bps: null, phase: "running", folder: null, error: null, canopen };
}

/**
 * The card with one progress reading applied, as a new object so Svelte re-renders it; a reading that belongs to
 * another download (or a closed card) leaves the card untouched.
 */
export function withProgress(card: TransferCard | null, id: number, p: Transfer): TransferCard | null {
  return card?.id === id ? { ...card, done: p.done, total: p.total, bps: p.bps } : card;
}

/** The same download, saved: it reads the whole file even when its last chunk carried no total. */
export function finishTransfer(card: TransferCard | null, id: number, saved: { name: string; folder: string }): TransferCard | null {
  if (card?.id !== id) return card;
  return { ...card, name: saved.name, folder: saved.folder, done: card.total ?? card.done, phase: "done" };
}

/** The same download, failed with the reason the machine answered. */
export function failTransfer(card: TransferCard | null, id: number, error: string): TransferCard | null {
  return card?.id === id ? { ...card, phase: "failed", error } : card;
}

/** What a streamed download needs; every dependency is injectable so the flow can be tested without a network. */
export interface DownloadOptions {
  headers?: HeadersInit;
  signal?: AbortSignal;
  fetch?: typeof fetch;
  /** Where `hydroFiles` lives (the Android app); this page by default. */
  scope?: object;
  /** The clock the speed is measured with; `Date.now` by default. */
  now?: () => number;
}

const CANCELLED = "Descarga cancelada";

/**
 * Fetches a file as a stream, reporting every chunk (Content-Length gives the total) and resolving with the bytes.
 * Aborting `signal` stops the read; the message is "Descarga cancelada", which the card treats as the user's own.
 */
export async function downloadStream(
  url: string,
  opts: DownloadOptions,
  onProgress: (t: Transfer) => void,
): Promise<{ blob: Blob; total: number | null; mime: string }> {
  const doFetch = opts.fetch ?? fetch;
  const now = opts.now ?? Date.now;
  if (opts.signal?.aborted) throw new Error(CANCELLED);
  const res = await doFetch(url, { headers: opts.headers, signal: opts.signal });
  if (!res.ok) {
    const body = (await res.json?.().catch(() => null)) as { error?: string } | null;
    throw new Error(body?.error ?? res.statusText);
  }
  const length = Number(res.headers.get("content-length"));
  const total = Number.isFinite(length) && length > 0 ? length : null;
  const mime = (res.headers.get("content-type") ?? "").split(";")[0].trim();
  const reader = res.body?.getReader();
  const parts: Uint8Array[] = [];
  let done = 0;
  const started = now();
  const report = () => {
    const elapsed = now() - started;
    onProgress({ done, total, bps: elapsed > 0 ? (done / elapsed) * 1000 : null });
  };
  if (!reader) {
    const blob = await res.blob();
    parts.push(new Uint8Array(await blob.arrayBuffer()));
    done = blob.size;
    report();
    return { blob: new Blob(parts as unknown as BlobPart[], { type: mime }), total, mime };
  }
  for (;;) {
    if (opts.signal?.aborted) throw new Error(CANCELLED);
    const part = await reader.read();
    if (part.done) break;
    if (!part.value?.byteLength) continue;
    parts.push(part.value);
    done += part.value.byteLength;
    report();
  }
  if (opts.signal?.aborted) throw new Error(CANCELLED);
  return { blob: new Blob(parts as unknown as BlobPart[], { type: mime }), total, mime };
}

/** Streams a file and hands the bytes to the Android app's save path (`hydroFiles`), resolving with its answer. */
export async function downloadToDevice(
  url: string,
  name: string,
  opts: DownloadOptions,
  onProgress: (t: Transfer) => void,
): Promise<{ name: string; folder: string }> {
  const bridge = filesBridge(opts.scope);
  if (!bridge) throw new Error("La descarga no está disponible en este equipo");
  const { blob, mime } = await downloadStream(url, opts, onProgress);
  return saveToDevice(bridge, blob, name, mime);
}

let nextOp = 0;

/** Asks the Android app to do something with a saved file; false when there is no app bridge (a browser). */
function post(scope: object | undefined, message: object): boolean {
  const bridge = filesBridge(scope);
  if (!bridge) return false;
  bridge.postMessage(JSON.stringify({ ...message, id: `op-${Date.now().toString(36)}-${++nextOp}` }));
  return true;
}

/** Opens a saved download with whatever app Android has for its type (ACTION_VIEW on its content URI). */
export function openSaved(name: string, scope: object = globalThis): boolean {
  return post(scope, { op: "open", name });
}

/** Opens the system downloads app (DownloadManager's UI), where the saved file is listed. */
export function showDownloads(scope: object = globalThis): boolean {
  return post(scope, { op: "downloads" });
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
