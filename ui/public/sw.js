// Hydro's service worker (odd/tasks/browser-phone.md T2, S2 C; T4 for Web Push): it makes the page installable as a
// home-screen app, shows the notifications hydrod pushes and opens their console on a tap. It caches NOTHING. hydrod
// already answers the hashed chunks of /assets/ with "immutable" and index.html, sw.js and the manifest with
// "no-cache" (crates/hydrod/src/api.rs cache_ui), so a cache of this worker's own could only serve an old build. With
// no `fetch` listener every request — the document, /api/*, the WebSockets of consoles and events, the assets — goes
// straight to the daemon, and hydrod's own rules decide what a browser keeps.

// The worker takes over at once: an update replaces the previous one instead of waiting for every phone to close the
// app, so nobody keeps running an old worker.
self.addEventListener("install", () => {
  self.skipWaiting();
});

self.addEventListener("activate", (event) => {
  event.waitUntil(self.clients.claim());
});

/** The payload hydrod sent ({title, body, console_id, space_id, state, priority}), or an empty one. */
function payloadOf(event) {
  try {
    const data = event.data ? event.data.json() : null;
    return data && typeof data === "object" ? data : {};
  } catch {
    return {};
  }
}

/** The console id a payload names, when it is one hydrod makes; never anything else it could be turned into. */
function consoleIdOf(data) {
  const id = data && data.console_id;
  return typeof id === "string" && /^[\w-]{1,64}$/.test(id) ? id : null;
}

// A notification carries no conversation, a command or a tool input (hydrod sends a title and its state text only), and
// one per console: the same tag replaces the last notice of that console instead of stacking up.
//
// Its brand: the icon the manifest installs Hydro with, and a monochrome badge (white over transparency), which is the
// small silhouette Android draws in the status bar (browser-phone L13).
const ICON = "/icons/icon-192.png";
const BADGE = "/icons/badge-96.png";

self.addEventListener("push", (event) => {
  const data = payloadOf(event);
  const title = typeof data.title === "string" && data.title ? data.title : "Hydro";
  const body = typeof data.body === "string" ? data.body : "";
  const consoleId = consoleIdOf(data);
  const options = { body, icon: ICON, badge: BADGE, data };
  if (consoleId) options.tag = consoleId;
  event.waitUntil(self.registration.showNotification(title, options));
});

// The tap opens the console. The app already knows `#console=<id>` (ui/src/App.svelte `openFromHash`, the same link the
// desktop app opens a notification with), so an open Hydro window is taken there and a closed one is opened at it; a
// notification without a console only brings Hydro forward.
//
// The address is built from the worker's own scope, so it is always inside the app: Chrome and Android route a URL that
// an installed app owns into that app, and one outside its scope (or its manifest `id`) into a browser tab
// (odd/tasks/browser-phone.md L13). A browser that installs a plain shortcut instead of a WebAPK (Brave on Android does)
// still opens its own tab, which no page can change.
self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  const consoleId = consoleIdOf(event.notification.data);
  const url = self.registration.scope + (consoleId ? "#console=" + consoleId : "");
  event.waitUntil(
    self.clients.matchAll({ type: "window", includeUncontrolled: true }).then((windows) => {
      const open = windows.find((client) => client.url.startsWith(self.registration.scope));
      if (!open) return self.clients.openWindow(url);
      return Promise.resolve(open.navigate(url))
        .catch(() => {})
        .then(() => open.focus());
    }),
  );
});
