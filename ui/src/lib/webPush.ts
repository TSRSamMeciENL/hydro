// Web Push from a phone's browser (odd/tasks/browser-phone.md T4, S1, S3 D): hydrod already sends a browser the
// notification it sends the app (crates/hydrod/src/webpush.rs); this is the browser's side — who can subscribe at all,
// the switch's copy, and the operations a switch needs (enable, disable, re-sync, and the diagnostic test send). None of
// it is first-load code: Ajustes loads the section that uses it. Everything here is pure so ui/tests/webPush.test.ts
// pins it with fakes; the page's own globals and pwa.ts's notions of "a phone" and "installed" stay in
// WebPushSetting.svelte.
import type { api as Api } from "./api";

/** Where the endpoint this page registered is kept: the only way to notice a subscription the browser replaced. */
export const STORAGE_KEY = "hydro.webpush";

/** What this page last sent the daemon: the endpoint and the VAPID key it subscribed with. */
export interface Saved {
  endpoint: string;
  key: string;
}

/** localStorage, or anything with its three methods. */
export interface Store {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

/**
 * What the switch can say. `app` is never drawn (the Tauri apps have native notifications); `install` is an iPhone in
 * a tab, the one phone browser where Web Push needs the home-screen app; `unsupported` is a browser without the APIs
 * or an origin that is not a secure context; `owner` is the owner token, which is never revoked and so can never own a
 * browser subscription.
 */
export type State = "app" | "install" | "unsupported" | "owner" | "denied" | "on" | "off";

/** Everything the state depends on, read from the page once. */
export interface Env {
  /** Inside a Tauri app (`__TAURI_INTERNALS__`). */
  app: boolean;
  /** https, or http on a loopback name: a browser's secure context. */
  secure: boolean;
  /** `"serviceWorker" in navigator`. */
  serviceWorker: boolean;
  /** `"PushManager" in window`. */
  pushManager: boolean;
  /** `"Notification" in window`. */
  notification: boolean;
  /** `Notification.permission`. */
  permission: string;
  /** iPhone or iPad. */
  ios: boolean;
  /** Hydro opened from the home screen rather than a browser tab. */
  standalone: boolean;
  /** This session holds the owner token, not a paired device's key. */
  owner: boolean;
  /** The browser already has a subscription for this page. */
  subscribed: boolean;
}

/** The state of the switch on this page. */
export function webPushState(o: Env): State {
  if (o.app) return "app";
  // Before the APIs: iOS Safari in a tab exposes no PushManager at all, so the install is the real reason.
  if (o.ios && !o.standalone) return "install";
  if (!o.secure || !o.serviceWorker || !o.pushManager || !o.notification) return "unsupported";
  if (o.owner) return "owner";
  if (o.permission === "denied") return "denied";
  return o.permission === "granted" && o.subscribed ? "on" : "off";
}

/** The title, its explanation and whether the switch is offered, for every state Ajustes can show. */
export function webPushCopy(state: State): { title: string; hint: string; toggle: boolean; on: boolean } {
  switch (state) {
    case "install":
      return {
        title: "Instala Hydro en la pantalla de inicio primero",
        hint: "En iPhone y iPad, las notificaciones web solo llegan con Hydro añadido a la pantalla de inicio: Compartir → Agregar a pantalla de inicio.",
        toggle: false,
        on: false,
      };
    case "unsupported":
      return {
        title: "Este navegador no puede",
        hint: "No admite notificaciones web, o la página no se abre por HTTPS. Prueba con Safari o Chrome desde la dirección https del equipo.",
        toggle: false,
        on: false,
      };
    case "owner":
      return {
        title: "Solo en una sesión vinculada",
        hint: "Esta sesión es la del propietario y no puede suscribir el navegador. Abre Hydro en el teléfono con un enlace de vinculación para recibir avisos aquí.",
        toggle: false,
        on: false,
      };
    case "denied":
      return {
        title: "Permiso denegado",
        hint: "El navegador no pregunta otra vez. Activa las notificaciones para este sitio en sus ajustes (permisos del sitio → Notificaciones) y vuelve a esta pantalla.",
        toggle: false,
        on: false,
      };
    case "on":
      return {
        title: "Activadas",
        hint: "Este navegador recibe un aviso cuando un agente te espera o termina. Solo el título y su estado, nunca la conversación.",
        toggle: true,
        on: true,
      };
    case "off":
      return {
        title: "Desactivadas",
        hint: "Recibe en este navegador un aviso cuando un agente te espera o termina, con el mismo título y estado que el teléfono.",
        toggle: true,
        on: false,
      };
    default:
      return { title: "Notificaciones en este navegador", hint: "", toggle: false, on: false };
  }
}

/** The browser's own pieces this module touches: the worker's registration, Notification, and the subscription. */
export interface BrowserSub {
  endpoint: string;
  /** The browser's own JSON: `{endpoint, keys: {p256dh, auth}}`. Narrowed by `wireOf`. */
  toJSON(): unknown;
}

/** The body `POST /api/push/web` takes, read out of whatever the browser's `toJSON` returned. */
function wireOf(sub: BrowserSub): { endpoint: string; keys: { p256dh: string; auth: string } } {
  const json = (sub.toJSON() ?? {}) as { keys?: { p256dh?: unknown; auth?: unknown } };
  const keys = json.keys ?? {};
  return {
    endpoint: sub.endpoint,
    keys: { p256dh: typeof keys.p256dh === "string" ? keys.p256dh : "", auth: typeof keys.auth === "string" ? keys.auth : "" },
  };
}

export interface Browser {
  permission: string;
  requestPermission(): Promise<string>;
  /** The subscription this page has, if any (a browser may have lost it: cleared site data, a reinstall). */
  subscription(): Promise<BrowserSub | null>;
  /** Asks the browser for one, on a user gesture; `key` is the daemon's VAPID public key, already decoded. */
  subscribe(key: Uint8Array<ArrayBuffer>): Promise<BrowserSub>;
  drop(sub: BrowserSub): Promise<unknown>;
}

/** The daemon's three Web Push routes and the diagnostic one. */
export interface Server {
  /** `GET /api/push/web/key` → the VAPID public key, base64url. */
  key(): Promise<string>;
  /** `POST /api/push/web` → 204: this device now gets pushes on that endpoint. */
  save(sub: { endpoint: string; keys: { p256dh: string; auth: string } }): Promise<void>;
  /** `DELETE /api/push/web` → 204: this endpoint is not pushed to any more. */
  forget(endpoint: string): Promise<void>;
  /** `POST /api/push/web/test` → what each push service answered to a test notification, never its endpoint. */
  test(): Promise<TestReply>;
}

/** One push service's answer to a test notification, as `POST /api/push/web/test` answers it. */
export interface TestAnswer {
  /** `apple`, `fcm`, `mozilla`, `windows`. */
  service: string;
  /** Its HTTP status. */
  status: number;
  /** Why it refused, for a 4xx (Apple: `BadJwtToken`). */
  reason: string | null;
}

/** The answer of a test notification: one entry per browser this page's device holds. */
export interface TestReply {
  browsers: TestAnswer[];
}

/** The Spanish name of a push service of hydrod's allowlist. */
const SERVICES: Record<string, string> = { apple: "Apple", fcm: "Google", mozilla: "Mozilla", windows: "Microsoft" };

/**
 * What "Enviar una prueba" says after the daemon sent one: "Enviada" when every browser's push service took it, else the
 * first refusal in the service's own words ("El servicio de Apple rechazó la notificación: BadJwtToken"), which is what
 * makes a push that never arrives diagnosable without a log. Never an endpoint, a key or a token.
 */
export function testCopy(reply: TestReply): string {
  const answer = reply.browsers.find((b) => b.status < 200 || b.status >= 300);
  if (!answer) return "Enviada";
  const service = SERVICES[answer.service] ?? "notificaciones";
  // Status 0 is the daemon's own "nothing came back" (a timeout, a refused connection): no status the user can read.
  if (answer.status === 0) return `El servicio de ${service} no respondió`;
  // A service that forgot the subscription (404/410, which hydrod drops): the way back is switching them on again.
  if (answer.status === 404 || answer.status === 410) {
    return `El servicio de ${service} ya no conoce este navegador: desactiva y vuelve a activar las notificaciones`;
  }
  // A refusal with the service's own reason is the useful line; without one, its status is all there is to report.
  if (answer.reason) return `El servicio de ${service} rechazó la notificación: ${answer.reason}`;
  return `El servicio de ${service} respondió ${answer.status}`;
}

interface PushManagerLike {
  getSubscription(): Promise<BrowserSub | null>;
  subscribe(options: { userVisibleOnly: true; applicationServerKey: Uint8Array<ArrayBuffer> }): Promise<BrowserSub>;
}

interface NotificationLike {
  permission: string;
  requestPermission(): Promise<string>;
}

/** The browser's side, built from the page's own globals (and from a fake in a test). */
export function browserFrom(
  serviceWorker: { ready: Promise<{ pushManager: PushManagerLike }> } | undefined,
  notification: NotificationLike,
): Browser {
  const ready = () => (serviceWorker ? serviceWorker.ready : Promise.reject(new Error("el trabajador del servicio no está activo")));
  return {
    get permission() {
      return notification.permission;
    },
    requestPermission: () => notification.requestPermission(),
    subscription: () => (serviceWorker ? serviceWorker.ready.then((r) => r.pushManager.getSubscription()) : Promise.resolve(null)),
    subscribe: (key) => ready().then((r) => r.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key })),
    // A real PushSubscription answers `unsubscribe()`; nothing else is asked of it.
    drop: (sub) => (sub as { unsubscribe?: () => Promise<boolean> }).unsubscribe?.() ?? Promise.resolve(true),
  };
}

/**
 * The daemon's side over the UI's own client: the session's key (a paired device's) travels in the header as always,
 * so the owner token gets its 403 back and Ajustes shows the state instead of the switch.
 */
export function serverFrom(token: string, call: typeof Api): Server {
  return {
    key: async () => (await call<{ key: string }>(token, "GET", "/push/web/key")).key,
    save: async (sub) => void (await call(token, "POST", "/push/web", sub)),
    forget: async (endpoint) => void (await call(token, "DELETE", "/push/web", { endpoint })),
    test: async () => (await call<TestReply>(token, "POST", "/push/web/test")) ?? { browsers: [] },
  };
}

/** The base64url alphabet a browser's key uses, without its padding. */
const BASE64URL = /^[A-Za-z0-9_-]+$/;

/** The daemon's VAPID key as the bytes `PushManager.subscribe` takes (Safari rejects the string form). */
export function applicationServerKey(text: string): Uint8Array<ArrayBuffer> {
  if (!BASE64URL.test(text) || text.length % 4 === 1) throw new Error("la clave de las notificaciones no es válida");
  const plain = text.replace(/-/g, "+").replace(/_/g, "/");
  const atob = (globalThis as { atob?: (s: string) => string }).atob;
  if (!atob) throw new Error("la clave de las notificaciones no es válida");
  const binary = atob(plain + "=".repeat((4 - (plain.length % 4)) % 4));
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

/** The endpoint and key this page sent, from the store; anything else there is ignored. */
export function loadSaved(store: Store): Saved | null {
  try {
    const v: unknown = JSON.parse(store.getItem(STORAGE_KEY) ?? "null");
    if (!v || typeof v !== "object") return null;
    const { endpoint, key } = v as { endpoint?: unknown; key?: unknown };
    return typeof endpoint === "string" && endpoint && typeof key === "string" && key ? { endpoint, key } : null;
  } catch {
    return null;
  }
}

const save = (store: Store, s: Saved) => store.setItem(STORAGE_KEY, JSON.stringify(s));
const clear = (store: Store) => store.removeItem(STORAGE_KEY);

/**
 * Turns the switch on, on that tap: the browser asks for the permission (only a gesture may), subscribes with the
 * daemon's key and tells the daemon where to push. Returns the state to draw: `on`, `denied`, or `off` when the user
 * dismissed the prompt without answering. A daemon that refuses the subscription throws, and the browser drops the
 * subscription it just made: nothing would ever push to it.
 */
export async function enable(browser: Browser, server: Server, store: Store): Promise<State> {
  let permission = browser.permission;
  if (permission !== "granted") permission = await browser.requestPermission();
  if (permission !== "granted") return permission === "denied" ? "denied" : "off";
  const saved = loadSaved(store);
  const key = await server.key();
  const sub = await browser.subscribe(applicationServerKey(key));
  try {
    await server.save(wireOf(sub));
  } catch (e) {
    // The daemon refused this browser (a 403 from the owner token, a 409 with no room left): a subscription nothing
    // pushes to would leave "off" unreachable, because the permission cannot be asked again.
    await browser.drop(sub).catch(() => {});
    throw e;
  }
  if (saved && saved.endpoint !== sub.endpoint) await server.forget(saved.endpoint).catch(() => {});
  save(store, { endpoint: sub.endpoint, key });
  return "on";
}

/**
 * Turns it off: the daemon stops pushing first (a subscription dropped here can no longer tell it which endpoint to
 * forget), then the browser drops its subscription. A daemon that refuses leaves both sides as they were, so the
 * switch can be tried again.
 */
export async function disable(browser: Browser, server: Server, store: Store): Promise<State> {
  const sub = await browser.subscription();
  const saved = loadSaved(store);
  const endpoint = sub?.endpoint ?? saved?.endpoint;
  if (endpoint) await server.forget(endpoint);
  if (sub) await browser.drop(sub);
  clear(store);
  return "off";
}

export type Outcome = "none" | "sent" | "resynced" | "dropped" | "unchanged";

/**
 * Reconciles the three records of one subscription (the browser's, this page's and the daemon's) when Ajustes opens:
 * a subscription the browser made or dropped by itself, and a VAPID key hydrod rotated (its file replaced), each end
 * with the daemon pushing to the browser's current endpoint under the current key.
 */
export async function resync(browser: Browser, server: Server, store: Store): Promise<Outcome> {
  const sub = await browser.subscription();
  const saved = loadSaved(store);
  if (!sub) {
    if (!saved) return "none";
    await server.forget(saved.endpoint);
    clear(store);
    return "dropped";
  }
  const key = await server.key();
  const adopt = async (s: BrowserSub, replaced: string | null) => {
    await server.save(wireOf(s));
    if (replaced && replaced !== s.endpoint) await server.forget(replaced).catch(() => {});
    save(store, { endpoint: s.endpoint, key });
  };
  if (!saved) {
    await adopt(sub, null);
    return "sent";
  }
  if (saved.key !== key) {
    // The daemon signs its pushes with a key this subscription was not made for: the browser makes a new one.
    const fresh = await browser.subscribe(applicationServerKey(key));
    await adopt(fresh, saved.endpoint);
    return "resynced";
  }
  if (saved.endpoint !== sub.endpoint) {
    await adopt(sub, saved.endpoint);
    return "resynced";
  }
  return "unchanged";
}
