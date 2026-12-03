import { test } from "node:test";
import assert from "node:assert/strict";
import { desktopChrome, tauriInvoke } from "../src/lib/events.ts";
import { maximizeLook, windowControls } from "../src/lib/titlebar.ts";
import { RAIL, RAIL_ICON } from "../src/lib/panels.ts";

/** A stand-in for the `invoke` Tauri injects: records each command and answers `is_maximized` from `state`. */
function fakeTauri(state = { maximized: false }) {
  const calls: string[] = [];
  const internals = {
    invoke(cmd: string) {
      calls.push(cmd);
      if (cmd === "plugin:window|toggle_maximize") state.maximized = !state.maximized;
      return Promise.resolve(cmd === "plugin:window|is_maximized" ? state.maximized : null);
    },
  };
  return { calls, state, win: { __TAURI_INTERNALS__: internals } };
}

test("the browser and the phone have no Tauri invoke, and nothing breaks looking for it", () => {
  assert.equal(tauriInvoke({}), null);
  assert.equal(tauriInvoke(undefined), null);
  assert.equal(tauriInvoke({ __TAURI_INTERNALS__: {} }), null);
  assert.equal(tauriInvoke({ __TAURI_INTERNALS__: { invoke: "x" } }), null);
  assert.equal(typeof tauriInvoke(fakeTauri().win), "function");
});

test("Hydro draws its own title bar only inside the desktop app's window", () => {
  const { win } = fakeTauri();
  assert.equal(desktopChrome(true, win), true, "desktop app");
  assert.equal(desktopChrome(false, win), false, "a Tauri page that is not the desktop client");
  assert.equal(desktopChrome(true, {}), false, "?client=desktop opened in a browser: the browser has its own frame");
  assert.equal(desktopChrome(false, {}), false, "browser or phone");
});

test("the window buttons call the window plugin of the calling window", async () => {
  const t = fakeTauri();
  const w = windowControls(tauriInvoke(t.win)!);
  await w.minimize();
  await w.close();
  assert.deepEqual(t.calls, ["plugin:window|minimize", "plugin:window|close"]);
});

test("maximize toggles the window and reports the state it ended in", async () => {
  const t = fakeTauri();
  const w = windowControls(tauriInvoke(t.win)!);
  assert.equal(await w.isMaximized(), false);
  assert.equal(await w.toggleMaximize(), true);
  assert.equal(await w.toggleMaximize(), false);
  assert.deepEqual(t.calls, [
    "plugin:window|is_maximized",
    "plugin:window|toggle_maximize",
    "plugin:window|is_maximized",
    "plugin:window|toggle_maximize",
    "plugin:window|is_maximized",
  ]);
});

test("the maximize button shows restore while the window is maximized", () => {
  assert.equal(maximizeLook(false).label, "Maximizar");
  assert.equal(maximizeLook(true).label, "Restaurar");
  assert.notEqual(maximizeLook(false).path, maximizeLook(true).path, "a different icon for each state");
});

test("the collapsed review rail is slim, holds its labels and keeps small icons", () => {
  assert.equal(RAIL, 44, "hydro-floating S1: the Revisión rail is 44 px");
  assert.equal(RAIL_ICON, 17, "the mockup's 17 px rail icons (T11 fidelity)");
});
