import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import { watchPreloadReload } from "./lib/preloadReload";
import { applyAccent, loadAccent } from "./lib/accent";

// Before mounting: a lazy chunk that fails on this page (a hydrod update left it running the old index.html) reloads
// it once, so the user gets the new chunks instead of "Failed to fetch dynamically imported module".
try {
  watchPreloadReload(window, window.sessionStorage);
} catch {
  // No sessionStorage (an opaque origin): leave the chunk's own error UI in place, nothing to guard a reload with.
}

// Chrome offers installing Hydro once, as an event that can arrive before the app has mounted (a worker still active
// from a previous visit): it is kept on the window here, in the first-load code, for the PWA chunk below and for a hint
// already on screen (odd/tasks/browser-phone.md T2, L12). `pwa.ts` owns the same two names (`EARLY_PROMPT_KEY`,
// `PROMPT_EVENT`) and cannot be imported here: it is a chunk of its own, loaded after the app paints.
window.addEventListener("beforeinstallprompt", (event) => {
  event.preventDefault();
  (window as { __hydroInstallPrompt?: Event }).__hydroInstallPrompt = event;
  window.dispatchEvent(new Event("hydro:install-prompt"));
});

// The accent colors picked in Ajustes (odd/tasks/accent-color.md S1, S2, S5, S7) are this device's own, kept in
// localStorage, and applied before mounting so the first paint already has them: the primary (the working state
// follows it) and the secondary ("Te necesita").
try {
  applyAccent(document.documentElement.style, loadAccent(localStorage));
  applyAccent(document.documentElement.style, loadAccent(localStorage, "secondary"), "secondary");
} catch {
  // No storage (an opaque origin): app.css's own palette stays.
}

mount(App, { target: document.getElementById("app")! });

// The PWA side (odd/tasks/browser-phone.md T2) is not first-load work: the worker registration and the Android install
// prompt are wanted a moment after the app paints, never before it, and they do nothing inside either Tauri app.
import("./lib/pwa")
  .then((pwa) => pwa.start(window))
  .catch(() => {});
