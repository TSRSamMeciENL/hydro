import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import { watchPreloadReload } from "./lib/preloadReload";

// Before mounting: a lazy chunk that fails on this page (a hydrod update left it running the old index.html) reloads
// it once, so the user gets the new chunks instead of "Failed to fetch dynamically imported module".
try {
  watchPreloadReload(window, window.sessionStorage);
} catch {
  // No sessionStorage (an opaque origin): leave the chunk's own error UI in place, nothing to guard a reload with.
}

mount(App, { target: document.getElementById("app")! });
