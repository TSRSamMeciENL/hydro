// Hydro's service worker (odd/tasks/browser-phone.md T2, S2 C): it makes the page installable as a home-screen app and
// gives Web Push a place to live. It caches NOTHING. hydrod already answers the hashed chunks of /assets/ with
// "immutable" and index.html with "no-cache" (crates/hydrod/src/api.rs cache_ui), so a cache of this worker's own
// could only serve an old build. With no `fetch` listener every request — the document, /api/*, the WebSockets of
// consoles and events, the assets — goes straight to the daemon, and hydrod's own rules decide what a browser keeps.

// The worker takes over at once: an update replaces the previous one instead of waiting for every phone to close the
// app, so nobody keeps running an old worker.
self.addEventListener("install", () => {
  self.skipWaiting();
});

self.addEventListener("activate", (event) => {
  event.waitUntil(self.clients.claim());
});

// Extension point for the Web Push task (odd/tasks/browser-phone.md T3/T4; not implemented yet): `push` shows the
// notification hydrod sends, and `notificationclick` opens the console its data names. They stay out of this file
// until that task writes them, so no half-working notification handler ships here.
