export interface Console {
  id: string;
  space_id: string;
  title: string;
  exited: boolean;
  pid: number | null;
  agent: AgentInfo | null;
}

export interface AgentInfo {
  kind: string;
  label: string;
  pid: number;
  /** working: printing output; waiting: quiet, most likely waiting for you. */
  state: "working" | "waiting";
}

export interface Space {
  id: string;
  name: string;
  cwd: string;
  consoles: Console[];
}

export interface TreeEntry {
  name: string;
  path: string;
  dir: boolean;
  size: number;
}

export type FileContent = { kind: "text"; text: string } | { kind: "binary" } | { kind: "too_large" };

export interface FileView {
  path: string;
  size: number;
  content: FileContent;
}

export type ChangeKind = "added" | "modified" | "deleted" | "renamed" | "copied" | "type_changed" | "untracked" | "conflicted";
export type LineKind = "context" | "add" | "del" | "no_newline";

export interface DiffLine {
  kind: LineKind;
  old: number | null;
  new: number | null;
  text: string;
}

export interface Hunk {
  header: string;
  old_start: number;
  old_lines: number;
  new_start: number;
  new_lines: number;
  lines: DiffLine[];
}

export interface FileDiff {
  path: string;
  old_path: string | null;
  kind: ChangeKind;
  binary: boolean;
  additions: number;
  deletions: number;
  hunks: Hunk[];
}

export interface Diff {
  files: FileDiff[];
  truncated: boolean;
}

export interface ChangedFile {
  path: string;
  old_path: string | null;
  kind: ChangeKind;
  staged: boolean;
  unstaged: boolean;
}

export interface GitStatus {
  branch: string | null;
  head: string | null;
  files: ChangedFile[];
}

export interface Branches {
  current: string | null;
  local: string[];
  remote: string[];
}

export interface PullRequest {
  number: number;
  title: string;
  author: string;
  state: "open" | "closed" | "merged";
  draft: boolean;
  head: string;
  base: string;
  head_sha: string;
  updated_at: string;
  url: string;
  body: string;
}

export interface PullList {
  repo: string;
  prs: PullRequest[];
}

export interface PullDetail {
  pr: PullRequest;
  diff: Diff;
}

export type Side = "LEFT" | "RIGHT";

export interface PrComment {
  id: number;
  author: string;
  body: string;
  created_at: string;
  url: string;
  path: string | null;
  line: number | null;
  side: Side | null;
  in_reply_to: number | null;
  outdated: boolean;
}

export interface ProcInfo {
  pid: number;
  name: string;
  cpu: number;
  memory: number;
}

export interface ConsoleProcess {
  console_id: string;
  space_id: string;
  space_name: string;
  title: string;
  pid: number | null;
  exited: boolean;
  idle_secs: number | null;
  cpu: number;
  memory: number;
  processes: ProcInfo[];
  agent: AgentInfo | null;
}

export interface Orphan {
  pid: number;
  name: string;
  console_title: string;
  space_name: string;
}

export interface ProcessReport {
  consoles: ConsoleProcess[];
  orphans: Orphan[];
}

export interface DirEntry {
  name: string;
  path: string;
  git: boolean;
}

export interface DirListing {
  path: string;
  parent: string | null;
  roots: string[];
  home: string | null;
  git: boolean;
  suggested_name: string;
  name_source: "git" | "folder";
  entries: DirEntry[];
}

export interface CommitInfo {
  sha: string;
  short: string;
  author: string;
  date: string;
  parents: string[];
  subject: string;
  body: string;
}

export interface CommitLog {
  commits: CommitInfo[];
  has_more: boolean;
}

export interface CommitDetail {
  commit: CommitInfo;
  diff: Diff;
}

/** "3h", "2d" — compact relative time for lists. */
export function ago(iso: string): string {
  const s = (Date.now() - Date.parse(iso)) / 1000;
  if (!Number.isFinite(s)) return "";
  if (s < 3600) return `${Math.max(1, Math.round(s / 60))}m`;
  if (s < 86400) return `${Math.round(s / 3600)}h`;
  if (s < 86400 * 60) return `${Math.round(s / 86400)}d`;
  return new Date(iso).toLocaleDateString();
}

const TOKEN_KEY = "hydro.token";

/** Takes `?token=` from the URL once, keeps it in localStorage and removes it from the address bar. */
export function initToken(): string | null {
  const url = new URL(location.href);
  const fromUrl = url.searchParams.get("token");
  if (fromUrl) {
    localStorage.setItem(TOKEN_KEY, fromUrl);
    url.searchParams.delete("token");
    history.replaceState(null, "", url);
  }
  return localStorage.getItem(TOKEN_KEY);
}

export function saveToken(token: string) {
  localStorage.setItem(TOKEN_KEY, token);
}

export function clearToken() {
  localStorage.removeItem(TOKEN_KEY);
}

export class Unauthorized extends Error {}

export async function api<T>(token: string, method: string, path: string, body?: unknown): Promise<T> {
  const res = await fetch(`/api${path}`, {
    method,
    headers: {
      Authorization: `Bearer ${token}`,
      ...(body === undefined ? {} : { "Content-Type": "application/json" }),
    },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (res.status === 401) throw new Unauthorized("unauthorized");
  if (!res.ok) {
    const err = await res.json().catch(() => ({ error: res.statusText }));
    throw new Error(err.error ?? res.statusText);
  }
  return res.status === 204 ? (undefined as T) : res.json();
}

export function consoleSocketUrl(token: string, id: string): string {
  const proto = location.protocol === "https:" ? "wss:" : "ws:";
  return `${proto}//${location.host}/api/consoles/${id}/ws?token=${encodeURIComponent(token)}`;
}

export function downloadUrl(token: string, spaceId: string, path: string): string {
  const q = new URLSearchParams({ path, token });
  return `/api/spaces/${spaceId}/file?${q}`;
}

export class Conflict extends Error {}

/** Uploads files into `dir`; throws Conflict when a name exists and overwrite is false. */
export async function upload(token: string, spaceId: string, dir: string, files: FileList | File[], overwrite: boolean) {
  const form = new FormData();
  for (const f of Array.from(files)) form.append("file", f, f.name);
  const q = new URLSearchParams({ path: dir });
  if (overwrite) q.set("overwrite", "1");
  const res = await fetch(`/api/spaces/${spaceId}/upload?${q}`, {
    method: "POST",
    headers: { Authorization: `Bearer ${token}` },
    body: form,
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
