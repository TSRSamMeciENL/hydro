export interface Console {
  id: string;
  space_id: string;
  title: string;
  /** The name the user gave it (`PATCH /consoles/{id}`); absent when it keeps its automatic title, and from older
   * daemons. Show `name ?? title` (consoleTabs.ts `consoleLabel`), never one of them alone. */
  name?: string;
  exited: boolean;
  pid: number | null;
  agent: AgentInfo | null;
  /** The distro when the console runs WSL; absent for Windows consoles and from older daemons. */
  wsl?: string;
}

/** `POST /spaces/{id}/consoles`; `command` is a console kind's own (`GET /api/shells`), `wsl: true` asks for a WSL
 * console in a Windows space (WSL spaces always get one). */
export interface CreateConsole {
  command?: string[];
  wsl?: boolean;
}

/** One console kind this machine can start (`GET /api/shells`): PowerShell, Command Prompt, Git Bash when it is
 * installed, or the WSL console. The route is absent from older daemons, which answer 404. */
export interface Shell {
  /** `powershell`, `cmd`, `git-bash`, `wsl`, or `shell` on a machine that is not Windows. */
  id: string;
  label: string;
  /** What to send as `CreateConsole.command`; absent for the WSL kind. */
  command?: string[];
  /** `true` for the WSL kind: its body is `{wsl: true}`, exactly as WSL consoles always started. */
  wsl?: boolean;
}

/** `POST /consoles/{id}/attachments`: `wsl_path` (`/mnt/<drive>/…`) only when the console runs WSL. */
export interface Attachment {
  path: string;
  name: string;
  size: number;
  wsl_path?: string;
}

/** working: printing output; waiting: quiet, most likely waiting for you (the only state that alerts); starting:
 * just started and loading; idle: quiet and nothing says it waits for you. */
export type AgentState = "working" | "waiting" | "starting" | "idle" | "error";

/** What an agent reported doing through its hooks: a tool call, its question, or a summary of its answer. */
export interface AgentActivity {
  text: string;
  /** RFC 3339: when it said so. */
  since: string;
}

export interface AgentInfo {
  kind: string;
  label: string;
  pid: number;
  state: AgentState;
  /** Absent from daemons older than phase 10, null from the terminal guess. */
  activity?: AgentActivity | null;
  /** Whether the state came from the agent's hooks or was guessed from the terminal. */
  source?: "hook" | "terminal";
  /** Pi, Claude Code and Codex only: whether its hooks reach the daemon; absent from older daemons (unknown). */
  hooks?: "reporting" | "silent";
}

/** A helper of a console's main Pi agent: one of its subagents or one of its background jobs
 * (`GET /consoles/{id}/helpers`, agent-state-precision S11). Never a command, prompt, path or output. */
export interface Helper {
  kind: "subagent" | "job";
  /** Opaque: only ever sent back with a stop (`POST /consoles/{id}/helpers/cancel`). */
  id: string;
  state: HelperState;
  /** The label its owner set: a subagent's agent name, or a job's own; never derived from a command. */
  label: string;
}

/** What a helper is doing, in the daemon's closed vocabulary; the UI never maps a raw status itself. */
export type HelperState = "queued" | "running" | "waiting" | "done" | "failed" | "cancelled";

export interface Space {
  id: string;
  name: string;
  cwd: string;
  consoles: Console[];
  /** When `cwd` is in a distro's filesystem (`\\wsl.localhost\<distro>\…`): the distro and the Linux path; absent
   * otherwise and from older daemons. */
  wsl?: { distro: string; path: string };
}

export interface TreeEntry {
  name: string;
  path: string;
  dir: boolean;
  size: number;
}

export type FileContent = { kind: "text"; text: string } | { kind: "binary" } | { kind: "too_large" };

/** `POST /spaces/{id}/reveal`: where the PC running that hydrod opened it. A folder opens itself; a file opens its
 * folder with the file selected (`dir: false`). */
export interface Revealed {
  /** The absolute path the file manager was given, as that PC sees it (a WSL space answers its `\\wsl.localhost\…`
   * UNC path). */
  path: string;
  dir: boolean;
}

export interface FileView {
  path: string;
  size: number;
  content: FileContent;
  /** The file's mtime in milliseconds since the epoch, sent back with a save so a file changed by someone else is
   * never overwritten; absent from daemons older than phase 17. */
  modified?: number;
  /** `false` when the daemon cannot save the file as text (its bytes are not UTF-8); absent means editable, and
   * older daemons never send it. */
  editable?: boolean;
  /** `true` when `file/view?head=1` sent only the first 2 MiB of a bigger text file (`size` is the real size); such a
   * text is read-only, since saving it would cut the file. */
  truncated?: boolean;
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
  /** A WSL console's processes inside its distro: names only, absent when there are none. */
  linux_processes?: string[];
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
  /** Drives, then one `\\wsl.localhost\<distro>` per WSL distro. */
  roots: string[];
  /** `roots` with the names to show (a distro reads `<distro> (WSL)`); absent from older daemons. */
  named_roots?: { name: string; path: string }[];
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

/** A non-2xx answer, keeping its status: callers can tell "this daemon has no such route" (404) from a failure. */
export class HttpError extends Error {
  status: number;

  constructor(status: number, message: string) {
    super(message);
    this.name = "HttpError";
    this.status = status;
  }
}

/** This daemon's preferences (`GET/PUT /api/preferences`). */
export interface Preferences {
  /** Show the entries `.gitignore` hides in a space's files tree. */
  show_ignored: boolean;
}

/** Listeners of a saved preference: Settings and any Files panel, mounted or not. */
const preferenceListeners = new Set<(prefs: Preferences) => void>();

/** Calls `fn` with every saved preference until the returned function is called, so a panel that stays mounted under
 * the Settings sheet follows the switch instead of reading it once. */
export function onPreferences(fn: (prefs: Preferences) => void): () => void {
  preferenceListeners.add(fn);
  return () => {
    preferenceListeners.delete(fn);
  };
}

const preferenceOf = (p: Preferences): Preferences => ({ show_ignored: p?.show_ignored === true });

/** This machine's preferences; a daemon older than phase 17 answers 404 and hides the ignored files. */
export async function getPreferences(token: string): Promise<Preferences> {
  try {
    return preferenceOf(await api<Preferences>(token, "GET", "/preferences"));
  } catch (e) {
    if (e instanceof HttpError && e.status === 404) return { show_ignored: false };
    throw e;
  }
}

/** Stores the preference on the machine `token` reaches and tells every listener; a rejected body reaches none. */
export async function setPreferences(token: string, prefs: Preferences): Promise<Preferences> {
  const saved = preferenceOf(await api<Preferences>(token, "PUT", "/preferences", prefs));
  for (const fn of preferenceListeners) fn(saved);
  return saved;
}

/** Where each paired machine's key is valid; the token of the machine serving the UI is not listed (same origin). */
const origins = new Map<string, string>();

/** Calls made with `key` go to the paired machine at `url` (cross-origin, Bearer header, no cookies). */
export function useOrigin(key: string, url: string) {
  origins.set(key, url);
}

export function forgetOrigin(key: string) {
  origins.delete(key);
}

export const isRemote = (token: string) => origins.has(token);
export const remote = (token: string) => origins.get(token) ?? "";
export const credentials = (token: string): RequestCredentials => (isRemote(token) ? "omit" : "same-origin");

/** What a failed answer says: the daemon's `{"error"}`, else its HTTP status and a short plain-text body. */
export function errorText(status: number, statusText: string, body: string): string {
  let text = body.trim();
  try {
    const msg = JSON.parse(body)?.error;
    if (typeof msg === "string" && msg.trim()) return msg.trim();
    // An empty `error` says nothing more than the status does.
    if (typeof msg === "string") text = "";
  } catch {}
  const head = `HTTP ${status}${statusText ? ` ${statusText}` : ""}`;
  return text && text.length <= 300 && !text.startsWith("<") ? `${head}: ${text}` : head;
}

/** Never empty, so an error is never shown as a blank or a bare "error". */
export const errorMessage = (e: unknown): string =>
  (e instanceof Error ? e.message || e.name : e == null ? "" : String(e)) || "Error desconocido";

export async function api<T>(token: string, method: string, path: string, body?: unknown): Promise<T> {
  let res: Response;
  try {
    res = await fetch(`${remote(token)}/api${path}`, {
      method,
      headers: {
        Authorization: `Bearer ${token}`,
        ...(body === undefined ? {} : { "Content-Type": "application/json" }),
      },
      body: body === undefined ? undefined : JSON.stringify(body),
      credentials: credentials(token),
    });
  } catch (e) {
    throw new Error(`No se puede llegar a hydrod: ${errorMessage(e)}`);
  }
  if (res.status === 401) throw new Unauthorized("unauthorized");
  if (!res.ok) throw new HttpError(res.status, errorText(res.status, res.statusText, await res.text().catch(() => "")));
  if (res.status === 204) return undefined as T;
  return res.json().catch((e) => {
    throw new Error(`Respuesta inválida de hydrod (HTTP ${res.status}): ${errorMessage(e)}`);
  });
}

/** Browsers cannot set headers on a WebSocket, so this is the one place a key travels in a URL. */
function socketUrl(token: string, path: string): string {
  const at = remote(token) ? new URL(remote(token)) : location;
  const proto = at.protocol === "https:" ? "wss:" : "ws:";
  return `${proto}//${at.host}/api${path}?token=${encodeURIComponent(token)}`;
}

export const consoleSocketUrl = (token: string, id: string) => socketUrl(token, `/consoles/${id}/ws`);

/** Live agent changes and notifications of the machine `token` belongs to. */
export const eventsSocketUrl = (token: string) => socketUrl(token, "/events");
