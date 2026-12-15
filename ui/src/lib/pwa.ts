// Hydro installs as a home-screen app from a phone browser served by hydrod over https (odd/tasks/browser-phone.md T2,
// S2 C): a minimal service worker makes the page installable, and a one-time hint tells the owner how to add it. Neither
// Tauri app is a browser (the desktop one loads 127.0.0.1 through WebView2, the APK serves the same ui/dist from
// tauri.localhost), so nothing here runs there. Loaded after the app mounts: none of it is first-load bytes.

/** The service worker hydrod serves from the site root; its scope is the whole app, and its source is the file. */
export const SERVICE_WORKER_URL = "/sw.js";

/** Where "no volver a mostrar" of the install hint is kept. */
export const HINT_KEY = "hydro.installHint.dismissed";

/** Chrome's own event: the deferred install prompt, offered only to a browser that can install the page. */
export const BEFORE_INSTALL = "beforeinstallprompt";

/** Where `main.ts`, which runs before this module's chunk arrives, keeps an early install prompt: the page object. */
export const EARLY_PROMPT_KEY = "__hydroInstallPrompt";

/** What `main.ts` dispatches after keeping one, so a hint already on screen shows its button (this module is late). */
export const PROMPT_EVENT = "hydro:install-prompt";

export type Platform = "ios" | "android" | null;

/** What the hint offers: Safari's two taps, or the browser's install prompt behind a button. */
export type HintKind = "ios" | "install";

/** The deferred prompt and the two calls it is good for. */
export interface InstallPrompt {
  preventDefault(): void;
  prompt(): Promise<unknown>;
}

interface Origin {
  protocol: string;
  hostname: string;
}

interface Store {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

/** The part of `window` the PWA side needs; `navigator` is only ever read for its service worker. */
export interface PwaWindow {
  location: Origin;
  navigator: object;
  addEventListener(type: string, listener: (event: Event) => void): void;
  __TAURI_INTERNALS__?: unknown;
  [EARLY_PROMPT_KEY]?: unknown;
}

/** Loopback names: a desktop browser pointed at hydrod directly is still a secure context. */
const LOOPBACK = new Set(["localhost", "127.0.0.1"]);

/** https, or http on a loopback name: the two origins a browser treats as a secure context. */
export function pwaOrigin(o: Origin): boolean {
  return o.protocol === "https:" || LOOPBACK.has(o.hostname);
}

/** Whether a service worker belongs in this page: a browser, and a secure origin to register it from. */
export function shouldRegister(o: Origin & { tauri: boolean; serviceWorker: boolean }): boolean {
  return !o.tauri && o.serviceWorker && pwaOrigin(o);
}

let prompt: InstallPrompt | null = null;

/** Cards waiting for the prompt: the hint on the Machines screen, which may have mounted before the event arrived. */
const waiting = new Set<() => void>();

/** Takes what the entry kept (`main.ts` hears the event before this chunk exists) and leaves the page object clean. */
function adopt(win: PwaWindow): void {
  const early = win[EARLY_PROMPT_KEY] as InstallPrompt | undefined;
  if (!early) return;
  delete win[EARLY_PROMPT_KEY];
  prompt = early;
}

/**
 * Keeps the deferred install prompt from page load, so the phone screens' hint can offer it later: what the entry kept
 * before mounting, the event itself while this page lives, and the entry's announcement of it to the cards below.
 */
export function watchInstallPrompt(win: PwaWindow): void {
  adopt(win);
  win.addEventListener(BEFORE_INSTALL, (event: Event) => {
    const install = event as unknown as InstallPrompt;
    install.preventDefault();
    prompt = install;
  });
  win.addEventListener(PROMPT_EVENT, () => {
    adopt(win);
    for (const told of [...waiting]) told();
  });
}

/** Told when a prompt arrives after the card mounted; answers the way to stop listening. */
export function onInstallPrompt(told: () => void): () => void {
  waiting.add(told);
  return () => void waiting.delete(told);
}

/** Whether a prompt is waiting to be offered. */
export function pendingInstallPrompt(): boolean {
  return prompt !== null;
}

/** Takes the waiting prompt: it answers one `prompt()` call and nothing after it. */
export function takeInstallPrompt(): InstallPrompt | null {
  const taken = prompt;
  prompt = null;
  return taken;
}

/**
 * Registers the service worker and keeps the install prompt: the page's whole PWA side, after mounting. A refused
 * registration (a browser in private mode, an origin the user blocked) leaves the app exactly as before.
 */
export function start(win: PwaWindow): void {
  if (win.__TAURI_INTERNALS__ || !pwaOrigin(win.location)) return;
  watchInstallPrompt(win);
  (win.navigator as { serviceWorker?: { register(url: string): Promise<unknown> } }).serviceWorker?.register(SERVICE_WORKER_URL).catch(() => {});
}

/** iPhone, iPad or Android: iPhone and iPad read their own user agent, iPadOS 13+ says it is a Mac with touch. */
export function platformOf(userAgent: string, touchPoints = 0): Platform {
  if (/iPhone|iPad|iPod/.test(userAgent)) return "ios";
  if (/Macintosh/.test(userAgent) && touchPoints > 1) return "ios";
  return /Android/.test(userAgent) ? "android" : null;
}

/** Whether Hydro is already on the home screen (its own window) rather than in a browser tab. */
export function isStandalone(win: { matchMedia?: (query: string) => { matches: boolean }; navigator?: object }): boolean {
  const ios = (win.navigator as { standalone?: boolean } | undefined)?.standalone;
  return (win.matchMedia?.("(display-mode: standalone)").matches ?? false) || ios === true;
}

/**
 * Whether the first screen with no session asks for a pairing code instead of offering the sign-in form: iOS gives a
 * home-screen app its own storage, so a phone that paired in Safari opens the installed app with nothing, and the code
 * it types is a new one from the computer (odd/tasks/browser-phone.md L15 bug 4). The Android app links its own
 * machines through its own screen and never gets here.
 */
export function installedNeedsCode(o: { standalone: boolean; token: boolean; app: boolean }): boolean {
  return o.standalone && !o.token && !o.app;
}

/** Which hint this page shows, if any: only a phone browser that can be installed, and only until it says no. */
export function installHint(o: { platform: Platform; app: boolean; standalone: boolean; dismissed: boolean; prompt: boolean }): HintKind | null {
  if (o.app || o.standalone || o.dismissed) return null;
  if (o.platform === "ios") return "ios";
  return o.platform === "android" && o.prompt ? "install" : null;
}

/** The second line of the hint, for the browser whose rules need saying: an iPhone's home-screen app is a session of its
 * own, so it asks for a code the first time it opens (browser-phone L15 bug 4); Android's shares the browser's. */
export function hintNote(kind: HintKind): string | null {
  return kind === "ios" ? "La app de la pantalla de inicio pide un código nuevo al abrirse: iOS la guarda aparte del navegador." : null;
}

/** Whether the hint was dismissed on this browser. */
export function hintDismissed(store: Store): boolean {
  return store.getItem(HINT_KEY) === "1";
}

/** Remembers the dismissal: the hint never comes back on this browser. */
export function dismissHint(store: Store): void {
  store.setItem(HINT_KEY, "1");
}
