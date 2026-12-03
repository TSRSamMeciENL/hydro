// Live updates from `GET /api/events`: agent changes land in the spaces at once and `notify` events become toasts;
// polling slows down to a safety refresh while the socket is up and comes back while it is down.
import type { AgentActivity, AgentState, Space } from "./api";

/** A console's agent changed; every field but the ids is null when the console has no agent any more. */
export interface AgentEvent {
  type: "agent";
  console_id: string;
  space_id: string;
  kind: string | null;
  label: string | null;
  state: AgentState | null;
  activity: AgentActivity | null;
  source: "hook" | "terminal" | null;
  /** Absent from older daemons and for agents without hooks. */
  hooks?: "reporting" | "silent" | null;
}

/** A main agent started waiting for the user or finished a turn. */
export interface NotifyEvent {
  type: "notify";
  console_id: string;
  space_id: string;
  kind: string;
  title: string;
  body: string;
}

/** A space or one of its consoles changed (created, renamed, reordered, deleted, exited): read the list again. */
export interface SpacesEvent {
  type: "spaces";
}

export type DaemonEvent = AgentEvent | NotifyEvent | SpacesEvent;

/** Whether `e` says the spaces or their consoles changed, so the caller reads `GET /api/spaces` again at once. A type
 *  guard: once it returns false, `e` is an agent or notify event again. An older daemon never sends it (the caller keeps
 *  its own poll). */
export const refreshesSpaces = (e: DaemonEvent): e is SpacesEvent => e.type === "spaces";

/** A notification shown in the page, for a console of `machine` (`CURRENT` or a paired machine's id). */
export interface Toast extends Omit<NotifyEvent, "type"> {
  id: number;
  machine: string;
}

/** The spaces with that console's agent as the event says; the same array when the console is not listed yet. */
export function applyAgent(spaces: Space[], e: AgentEvent): Space[] {
  if (!spaces.some((s) => s.consoles.some((c) => c.id === e.console_id))) return spaces;
  return spaces.map((s) => ({
    ...s,
    consoles: s.consoles.map((c) =>
      c.id !== e.console_id
        ? c
        : {
            ...c,
            agent:
              e.kind && e.label && e.state
                ? { kind: e.kind, label: e.label, pid: c.agent?.pid ?? 0, state: e.state, activity: e.activity, source: e.source ?? "terminal", ...(e.hooks && { hooks: e.hooks }) }
                : null,
          },
    ),
  }));
}

export function parseEvent(text: string): DaemonEvent | null {
  try {
    const e = JSON.parse(text);
    return e?.type === "agent" || e?.type === "notify" || e?.type === "spaces" ? e : null;
  } catch {
    return null;
  }
}

/** Wait before reconnect attempt `n` (0-based): 1 s, doubling, at most 30 s. */
export const backoff = (n: number) => Math.min(30_000, 1000 * 2 ** n);

/** How often the spaces refresh: a safety net while events arrive live, the old polling while they do not. */
export const pollEvery = (live: boolean) => (live ? 30_000 : 2_500);

/** Keeps a socket to `url` open, reconnecting with `backoff`; an older daemon without the endpoint just stays down.
 *  `onSocket` receives a way to send text frames while the socket is up, and `null` once it is down (or replaced), so a
 *  client can report on it — the viewed console goes over this socket. */
export function connectEvents(
  url: string,
  onEvent: (e: DaemonEvent) => void,
  onLive: (up: boolean) => void,
  onSocket?: (send: ((text: string) => void) | null) => void,
): () => void {
  let ws: WebSocket | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let tries = 0;
  let stopped = false;
  const open = () => {
    const s = (ws = new WebSocket(url));
    let up = false;
    s.onopen = () => {
      tries = 0;
      up = true;
      onSocket?.((text) => up && s.send(text));
      onLive(true);
    };
    s.onmessage = (m) => {
      const e = parseEvent(m.data);
      if (e) onEvent(e);
    };
    s.onclose = () => {
      up = false;
      onSocket?.(null);
      onLive(false);
      if (!stopped) timer = setTimeout(open, backoff(tries++));
    };
  };
  open();
  return () => {
    stopped = true;
    clearTimeout(timer);
    ws?.close();
  };
}

function ago(iso: string, now: number): string {
  const s = (now - Date.parse(iso)) / 1000;
  if (!Number.isFinite(s)) return "";
  if (s < 10) return "ahora mismo";
  if (s < 60) return `hace ${Math.floor(s)} s`;
  return s < 3600 ? `hace ${Math.floor(s / 60)} min` : `hace ${Math.floor(s / 3600)} h`;
}

/** "Bash: npm test · 3m ago"; empty without an activity. */
export function activityLine(a: AgentActivity | null | undefined, now: number): string {
  if (!a) return "";
  const when = ago(a.since, now);
  return when ? `${a.text} · ${when}` : a.text;
}

/** One toast per console, the newest, and at most three on screen. */
export function pushToast(list: Toast[], t: Toast): Toast[] {
  return [...list.filter((o) => o.console_id !== t.console_id || o.machine !== t.machine), t].slice(-3);
}

const CLIENT_KEY = "hydro.client";

/**
 * Whether the page runs in the desktop app, which loads it with `?client=desktop`: remembered for the session, so
 * reloads keep it, and `clean` is the address without the flag (null when there was none).
 */
export function desktopClient(url: URL, session: Pick<Storage, "getItem" | "setItem">): { desktop: boolean; clean: URL | null } {
  const flag = url.searchParams.get("client");
  let clean: URL | null = null;
  if (flag !== null) {
    if (flag === "desktop") session.setItem(CLIENT_KEY, flag);
    clean = new URL(url);
    clean.searchParams.delete("client");
  }
  return { desktop: session.getItem(CLIENT_KEY) === "desktop", clean };
}

export type Invoke = (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;

/** The IPC Tauri injects into the desktop and Android apps' windows; null in a browser. */
export function tauriInvoke(w: unknown): Invoke | null {
  const t = (w as { __TAURI_INTERNALS__?: { invoke?: unknown } } | undefined)?.__TAURI_INTERNALS__;
  return typeof t?.invoke === "function" ? (cmd, args) => (t.invoke as Invoke)(cmd, args) : null;
}

/** Whether the page runs in the Android app, which serves the bundled UI from tauri.localhost; kept for the session. */
export function mobileClient(loc: { hostname: string }, w: unknown, session: Pick<Storage, "getItem" | "setItem">): boolean {
  const here = loc.hostname === "tauri.localhost";
  if (here && tauriInvoke(w)) session.setItem(CLIENT_KEY, "mobile");
  return here && session.getItem(CLIENT_KEY) === "mobile";
}

/** Whether the page draws the window's title bar: the desktop app's window is frameless, a browser keeps its own. */
export const desktopChrome = (desktop: boolean, w: unknown) => desktop && !!tauriInvoke(w);

/**
 * Whether a `notify` event becomes an in-app toast: never in the desktop app, which shows native notifications; in a
 * browser while the page is visible, for this machine or, on the phone, any paired one.
 */
export function showsToast(o: { desktop: boolean; visible: boolean; phone: boolean; current: boolean }): boolean {
  return !o.desktop && o.visible && (o.phone || o.current);
}

/** The console named by `#console=<id>` (the desktop app opens notifications this way). */
export function consoleFromHash(hash: string): string | null {
  if (!hash.startsWith("#")) return null;
  const id = new URLSearchParams(hash.slice(1)).get("console");
  return id && /^[\w-]{1,64}$/.test(id) ? id : null;
}
