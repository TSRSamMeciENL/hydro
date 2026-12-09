// After a hydrod update an open page still runs the old `index.html`, whose lazy chunks the new build no longer serves:
// the dynamic import fails ("Failed to fetch dynamically imported module", v0.2.7). Vite reports exactly that as
// `vite:preloadError`, so the page reloads once and asks the new `index.html` for the chunks it names. A chunk that is
// still missing after the reload keeps the existing error UI instead of reloading forever.

/** Vite's documented window event for a dynamic import that failed. */
export const PRELOAD_ERROR_EVENT = "vite:preloadError";

/** Where the last automatic reload is stamped. */
export const RELOAD_KEY = "hydro.preloadReloadAt";

/** How long one reload blocks the next one, so a chunk that is still missing never reloads forever. */
export const RELOAD_WINDOW_MS = 10_000;

/** The part of `window` this needs, so the decision is testable without a browser. */
export interface ReloadWindow {
  addEventListener(type: string, listener: () => void): void;
  location: { reload(): void };
}

/** The part of `sessionStorage` this needs. */
export interface ReloadStore {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

/** Reloads the page on a failed lazy chunk, at most once per `RELOAD_WINDOW_MS`. */
export function watchPreloadReload(win: ReloadWindow, storage: ReloadStore, now: () => number = Date.now): void {
  win.addEventListener(PRELOAD_ERROR_EVENT, () => {
    const at = now();
    const last = Number(storage.getItem(RELOAD_KEY));
    if (last > 0 && at - last < RELOAD_WINDOW_MS) return;
    storage.setItem(RELOAD_KEY, String(at));
    win.location.reload();
  });
}
