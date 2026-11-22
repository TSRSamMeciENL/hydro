// The Android app's native side through the IPC Tauri injects (no npm dependency): plugin events, the FCM token each
// paired machine pushes to, system notifications and their taps. Loaded only inside the app.
import type { PairedEntry } from "./machines";

type Store = Pick<Storage, "getItem" | "setItem">;
type Internals = {
  invoke(cmd: string, args?: Record<string, unknown>): Promise<unknown>;
  transformCallback(cb: (m: unknown) => void, once?: boolean): number;
  unregisterCallback?(id: number): void;
};
type Put = (key: string, token: string) => Promise<unknown>;
type Del = (key: string) => Promise<unknown>;

const internals = (w: unknown) => (w as { __TAURI_INTERNALS__?: Internals } | null)?.__TAURI_INTERNALS__;

/**
 * Calls `cb` with each `event` of `plugin`, in the order they were sent (a channel's messages carry their index, like
 * Tauri's own `Channel`); resolves to the function that stops listening.
 */
export async function listen<T>(w: unknown, plugin: string, event: string, cb: (payload: T) => void): Promise<() => Promise<void>> {
  const t = internals(w);
  if (typeof t?.invoke !== "function" || typeof t.transformCallback !== "function") throw new Error("Not in the Hydro app");
  let next = 0;
  const early = new Map<number, T>();
  const id = t.transformCallback((raw) => {
    const m = raw as { message?: T; index: number; end?: boolean };
    if (m.end) return;
    early.set(m.index, m.message as T);
    while (early.has(next)) {
      const message = early.get(next) as T;
      early.delete(next++);
      cb(message);
    }
  });
  await t.invoke(`plugin:${plugin}|register_listener`, { event, handler: `__CHANNEL__:${id}` });
  return async () => {
    await t.invoke(`plugin:${plugin}|remove_listener`, { event, channelId: id });
    t.unregisterCallback?.(id);
  };
}

const SENT = "hydro.push";

/** Which push token each paired machine has, by its device id; never shown or logged. */
export function loadSent(store: Pick<Storage, "getItem">): Record<string, string> {
  try {
    const v: unknown = JSON.parse(store.getItem(SENT) ?? "{}");
    return v && typeof v === "object" && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).filter(([, t]) => typeof t === "string")) : {};
  } catch {
    return {};
  }
}

/**
 * Sends `token` to every paired machine that does not have it yet, each with its own key. A machine that fails (off,
 * revoked, an older hydrod) joins `skip` and waits for the next start, link or token; forgotten machines drop out.
 */
export async function syncPush(list: readonly PairedEntry[], token: string, store: Store, skip: Set<string>, put: Put): Promise<void> {
  const sent = loadSent(store);
  const done: Record<string, string> = {};
  await Promise.all(
    list
      .filter((e) => sent[e.device_id] !== token && !skip.has(e.device_id))
      .map((e) =>
        put(e.key, token).then(
          () => void (done[e.device_id] = token),
          () => void skip.add(e.device_id),
        ),
      ),
  );
  const now = { ...loadSent(store), ...done };
  store.setItem(SENT, JSON.stringify(Object.fromEntries(list.filter((e) => now[e.device_id]).map((e) => [e.device_id, now[e.device_id]]))));
}

/** Before a machine is forgotten it stops pushing to this phone; an unreachable one is forgotten all the same. */
export async function forgetPush(entry: PairedEntry, store: Store, del: Del): Promise<void> {
  await del(entry.key).catch(() => {});
  const { [entry.device_id]: _, ...rest } = loadSent(store);
  store.setItem(SENT, JSON.stringify(rest));
}

type PushData = { console_id?: unknown; device_id?: unknown };

/** The paired machine and console a tapped notification opens (its data comes from hydrod's push), else null. */
export function clickTarget(payload: unknown, paired: readonly PairedEntry[]): { machine: string; console: string } | null {
  const d = (payload as { data?: PushData } | null)?.data;
  const machine = d?.device_id;
  const id = d?.console_id;
  if (typeof machine !== "string" || typeof id !== "string" || !/^[\w-]{1,64}$/.test(id)) return null;
  return paired.some((e) => e.device_id === machine) ? { machine, console: id } : null;
}

/** Android notification ids: one per console, so its next notification replaces the last one (like the push's tag). */
function noticeId(text: string): number {
  let h = 2166136261;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619) >>> 0;
  return (h % 2147483646) + 1;
}

/**
 * What a push that arrived while the app is open shows: FCM leaves it to the app, so it becomes a system notification
 * on the "agents" channel. The app's own notifications come back as `source: "local"` and must not loop.
 */
export function pushNotice(payload: unknown) {
  const p = payload as { source?: string; title?: string; body?: string; extra?: PushData & Record<string, unknown> } | null;
  if (p?.source !== "push" || !p.title) return null;
  const extra = p.extra ?? {};
  return { options: { id: noticeId(String(extra.console_id ?? p.title)), title: p.title, body: p.body ?? "", channelId: "agents", autoCancel: true, extra } };
}

export interface AppHooks {
  /** The paired machines as they are now. */
  paired: () => PairedEntry[];
  /** Opens a paired machine's console: a notification was tapped. */
  open: (machine: string, consoleId: string) => void;
  /** Whether Android lets the app notify. */
  push: (on: boolean) => void;
  /** Calls a paired machine with its key (`api` in api.ts). */
  api: (key: string, method: string, path: string, body?: unknown) => Promise<unknown>;
}

/**
 * Starts the app's native side: the FCM token goes to every paired machine (again when Android rotates it), pushes
 * that arrive in the foreground become system notifications, and a tap (also the one that launched the app) opens
 * its console. `register` asks again after a link; `forget` runs before a machine is forgotten.
 */
export function start(w: unknown, store: Store, hooks: AppHooks) {
  const t = internals(w)!;
  const invoke = (cmd: string, args?: Record<string, unknown>) => t.invoke(cmd, args);
  const notify = "plugin:notifications|";
  let token: string | null = null;
  const skip = new Set<string>();
  const put: Put = (key, token) => hooks.api(key, "PUT", "/devices/self/push", { token });
  const del: Del = (key) => hooks.api(key, "DELETE", "/devices/self/push");
  const sync = () => (token ? syncPush(hooks.paired(), token, store, skip, put) : Promise.resolve());
  async function register() {
    skip.clear();
    try {
      // Asks for the notification permission itself the first time.
      token = String(await invoke(`${notify}register_for_push_notifications`));
    } catch {
      return hooks.push(false);
    }
    hooks.push(true);
    await sync();
  }
  const ignore = () => {};
  listen<{ token?: string }>(w, "notifications", "push-token", (p) => {
    if (!p?.token) return;
    token = p.token;
    skip.clear();
    app.ready = sync();
  }).catch(ignore);
  listen(w, "notifications", "notification", (p) => {
    const n = pushNotice(p);
    if (n) invoke(`${notify}notify`, n).catch(ignore);
  }).catch(ignore);
  // A tap that launched the app waits in the plugin until a click listener says it is there.
  listen(w, "notifications", "notificationClicked", (p) => {
    const t = clickTarget(p, hooks.paired());
    if (t) hooks.open(t.machine, t.console);
  })
    .then(() => invoke(`${notify}set_click_listener_active`, { active: true }))
    .catch(ignore);
  const app = {
    ready: register(),
    register: () => (app.ready = register()),
    sync: () => (app.ready = sync()),
    forget: (e: PairedEntry) => forgetPush(e, store, del),
  };
  return app;
}
