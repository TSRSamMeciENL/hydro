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

type PushData = Record<string, unknown>;

/**
 * One data field of a tap, as the notifications plugin posts it (`{data: {console_id}}`), as the app's own
 * `hydroPushClick` bridge posts it (the flat object), or in camelCase; trimmed, and only ever a string.
 */
function field(d: PushData | null, name: string): string | null {
  const camel = name.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());
  const v = d?.[name] ?? d?.[camel];
  const text = typeof v === "string" ? v.trim() : "";
  return text || null;
}

/** The paired machine and console a tapped notification opens (its data comes from hydrod's push), else null. */
export function clickTarget(payload: unknown, paired: readonly PairedEntry[]): { machine: string; console: string } | null {
  const box = payload as { data?: unknown } | null;
  const raw = box && typeof box === "object" && box.data && typeof box.data === "object" ? box.data : payload;
  const d = raw && typeof raw === "object" && !Array.isArray(raw) ? (raw as PushData) : null;
  const machine = field(d, "device_id");
  const id = field(d, "console_id");
  if (!machine || !id || !/^[\w-]{1,64}$/.test(id)) return null;
  return paired.some((e) => e.device_id === machine) ? { machine, console: id } : null;
}

/** The console a tap from the app's own `hydroPushClick` bridge names (its message is JSON), else null. */
export function bridgeClick(text: unknown, paired: readonly PairedEntry[]): { machine: string; console: string } | null {
  if (typeof text !== "string") return null;
  try {
    return clickTarget(JSON.parse(text), paired);
  } catch {
    return null;
  }
}

/** The action type the app's own notifications carry, and the action that opens the console. */
export const VIEW_CONSOLE = "hydro-console";
export const VIEW_CONSOLE_ACTION = "open";
/** The action type of a notification that answers a waiting permission request, and its two answers. */
export const APPROVAL = "hydro-approval";
export const APPROVAL_ALLOW = "allow";
export const APPROVAL_DENY = "deny";

/** The actions a notification the app shows offers; the plugin's `register_action_types` takes this shape. */
export function consoleActions() {
  return [
    { id: VIEW_CONSOLE, actions: [{ id: VIEW_CONSOLE_ACTION, title: "Ver consola" }] },
    {
      id: APPROVAL,
      actions: [
        { id: VIEW_CONSOLE_ACTION, title: "Ver consola" },
        { id: APPROVAL_ALLOW, title: "Aprobar" },
        { id: APPROVAL_DENY, title: "Denegar" },
      ],
    },
  ];
}

/** The page's end of the app's `hydroPushClick` bridge (MainActivity/PushClicks.kt); null without it. */
export function pushClicks(w: unknown): { postMessage: (m: string) => void; onmessage: ((e: { data: string }) => void) | null } | null {
  const b = (w as { hydroPushClick?: { postMessage?: unknown; onmessage?: unknown } } | null)?.hydroPushClick;
  if (!b || typeof b.postMessage !== "function") return null;
  return b as { postMessage: (m: string) => void; onmessage: ((e: { data: string }) => void) | null };
}

/** Android notification ids: one per console, so its next notification replaces the last one (like the push's tag). */
function noticeId(text: string): number {
  let h = 2166136261;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619) >>> 0;
  return (h % 2147483646) + 1;
}

/**
 * What a push that arrived while the app is open shows: FCM leaves it to the app, so it becomes a system notification
 * on the "agents" channel. The app's own notifications come back as `source: "local"` and must not loop. A push that
 * offers a waiting permission request's id also offers Aprobar and Denegar, which only carry that id.
 */
export function pushNotice(payload: unknown) {
  const p = payload as { source?: string; title?: string; body?: string; extra?: PushData & Record<string, unknown> } | null;
  if (p?.source !== "push" || !p.title) return null;
  const extra = p.extra ?? {};
  return {
    options: {
      id: noticeId(String(extra.console_id ?? p.title)),
      title: p.title,
      body: p.body ?? "",
      channelId: "agents",
      autoCancel: true,
      extra,
      actionTypeId: approvalOf(extra) ? APPROVAL : VIEW_CONSOLE,
    },
  };
}

/** The permission request id `d` carries, when it is one hydrod makes (32 hex characters); never anything else. */
function approvalOf(d: PushData | null): string | null {
  const id = field(d, "approval_id");
  return id && /^[0-9a-f]{32}$/.test(id) ? id : null;
}

/**
 * The permission request a notification or one of its actions names: its id and the machine to answer on, when both are
 * this phone's (a push's data, or the plugin's notification object holding it in `extra`). Null for any other
 * notification: nothing else ever answers a permission.
 */
export function approvalFrom(payload: unknown, paired: readonly PairedEntry[]): { machine: string; id: string } | null {
  const box = payload as { extra?: unknown; data?: unknown } | null;
  const raw = box && typeof box === "object" && box.extra && typeof box.extra === "object" ? box.extra : payload;
  const d = raw && typeof raw === "object" && !Array.isArray(raw) ? (raw as PushData) : null;
  const machine = field(d, "device_id");
  const id = approvalOf(d);
  if (!machine || !id || !paired.some((e) => e.device_id === machine)) return null;
  return { machine, id };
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
    if (n) invoke(`${notify}notify`, { options: n.options }).catch(ignore);
  }).catch(ignore);
  // A tap that launched the app waits in the plugin until a click listener says it is there.
  listen(w, "notifications", "notificationClicked", (p) => {
    const t = clickTarget(p, hooks.paired());
    if (t) hooks.open(t.machine, t.console);
  })
    .then(() => invoke(`${notify}set_click_listener_active`, { active: true }))
    .catch(ignore);
  // The tap that launched the app also reaches the page through the app's own bridge, which reads the intent itself:
  // the console opens on a cold start whatever the plugin's click bookkeeping comes to (PushClicks.kt). The message the
  // page posts first is what gives native a way to answer, so the click waiting there comes back on it.
  invoke(`${notify}register_action_types`, { types: consoleActions() }).catch(ignore);
  // Aprobar and Denegar on a notification answer the console's waiting permission request with this phone's key. Only
  // a paired machine that the notification itself named is called, and only with the request's id: hydrod decides
  // whether the answer is still worth anything, and a late or foreign one changes nothing there.
  listen<{ actionId?: string; notification?: unknown }>(w, "notifications", "actionPerformed", (p) => {
    const behavior = p?.actionId === APPROVAL_ALLOW ? "allow" : p?.actionId === APPROVAL_DENY ? "deny" : null;
    const target = behavior ? approvalFrom(p?.notification, hooks.paired()) : null;
    const entry = target && hooks.paired().find((e) => e.device_id === target.machine);
    if (behavior && entry && target) hooks.api(entry.key, "POST", `/approvals/${target.id}`, { behavior }).catch(ignore);
  }).catch(ignore);
  const bridge = pushClicks(w);
  if (bridge) {
    bridge.onmessage = (e) => {
      const t = bridgeClick(e?.data, hooks.paired());
      if (t) hooks.open(t.machine, t.console);
    };
    bridge.postMessage(JSON.stringify({ ready: true }));
  }
  const app = {
    ready: register(),
    register: () => (app.ready = register()),
    sync: () => (app.ready = sync()),
    forget: (e: PairedEntry) => forgetPush(e, store, del),
  };
  return app;
}
