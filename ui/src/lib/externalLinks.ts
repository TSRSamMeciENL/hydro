// Links that leave Hydro from the Android app (odd/tasks/updates.md S7, L13). The app's WebView has no second window
// and no new-window handler, so a link to another site replaced Hydro's own UI (a GitHub login page or 404) and never
// reached the browser. MainActivity injects `hydroOpen` (ExternalLinks.kt, http://tauri.localhost only), which opens
// the URL in the system browser; here the click is taken before the WebView navigates. Pure decisions plus one
// listener, installed only in the app: the desktop app and a browser change nothing.

/** The object WebViewCompat.addWebMessageListener injects: one URL string out, no reply. */
export type OpenBridge = { postMessage(message: string): void };

/** A click as far as this module cares: which element, and the browser's own escape hatches. */
export interface ClickEvent {
  target: unknown;
  defaultPrevented?: boolean;
  button?: number;
  metaKey?: boolean;
  ctrlKey?: boolean;
  shiftKey?: boolean;
  altKey?: boolean;
  preventDefault?(): void;
}

/** The injected `hydroOpen` object, only when it can take a message. */
export function openBridge(scope: unknown): OpenBridge | null {
  const b = (scope as { hydroOpen?: Partial<OpenBridge> } | null)?.hydroOpen;
  return b && typeof b.postMessage === "function" ? (b as OpenBridge) : null;
}

/**
 * Where a click leaves Hydro: `href` made absolute against `page`, only when it is https and another origin. The
 * page's own links, `#hash` and relative hrefs are its own; anything but https (`javascript:`, `mailto:`, `http:`) is
 * not ours to open.
 */
export function externalUrl(href: string | null | undefined, page: string): string | null {
  if (!href) return null;
  let url: URL;
  let here: URL;
  try {
    url = new URL(href, page);
    here = new URL(page);
  } catch {
    return null;
  }
  return url.protocol === "https:" && url.origin !== here.origin ? url.href : null;
}

/** The href of the `<a href>` a click is inside, else null (plain text, a button, an anchor without href). */
function linkHref(target: unknown): string | null {
  const a = (target as { closest?: (selector: string) => { getAttribute(name: string): string | null } | null } | null)?.closest?.("a[href]");
  return a ? a.getAttribute("href") : null;
}

/** A click's URL when it leaves Hydro, else null. A modified click or another mouse button keeps its own meaning. */
export function externalClick(e: ClickEvent, page: string): string | null {
  if (e.defaultPrevented || (e.button ?? 0) !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return null;
  return externalUrl(linkHref(e.target), page);
}

export interface Watchable {
  location: { href: string };
  document?: { addEventListener(type: "click", fn: (e: ClickEvent) => void, capture: boolean): void };
  __TAURI_INTERNALS__?: unknown;
}

const watched = new WeakSet<object>();

/**
 * Sends the app's outbound links to `hydroOpen` and stops the WebView from navigating to them: one capturing click
 * listener per window. Anything but the app (no bridge, no Tauri IPC) installs nothing, and a second call is a no-op.
 */
export function watchExternalLinks(w: Watchable): boolean {
  const bridge = openBridge(w);
  if (!bridge || !w.__TAURI_INTERNALS__ || typeof w.document?.addEventListener !== "function" || watched.has(w)) return false;
  watched.add(w);
  const document = w.document;
  document.addEventListener(
    "click",
    (e) => {
      const url = externalClick(e, w.location.href);
      if (!url) return;
      e.preventDefault?.();
      bridge.postMessage(url);
    },
    true,
  );
  return true;
}
