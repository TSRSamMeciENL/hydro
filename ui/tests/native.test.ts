// The Android app's native side (ui/src/lib/native.ts): which console a notification tap opens — from the
// notifications plugin and from the app's own `hydroPushClick` bridge (a cold start included) — and the "View
// console" action the app's notifications carry (odd/tasks/prs-and-notifications.md S2, S6).
import { test } from "node:test";
import assert from "node:assert/strict";
import type { PairedEntry } from "../src/lib/machines.ts";
import { bridgeClick, clickTarget, consoleActions, pushClicks, pushNotice, start, VIEW_CONSOLE, VIEW_CONSOLE_ACTION } from "../src/lib/native.ts";

const entry = (id: string): PairedEntry => ({ url: `http://100.64.0.${id.length}:7420`, device_id: id, key: `key-${id}`, name: id });
const paired = [entry("aa")];
const data = { console_id: "6f4a1c1e-7f4a-4ad1-9b0c-2b1d3f4e5a60", space_id: "s-1", device_id: "aa" };

function store(initial: Record<string, string> = {}) {
  const data = new Map(Object.entries(initial));
  return { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v) };
}

/** A stand-in for what Tauri injects: records invokes and hands out callback ids (fire them by hand). */
function fakeTauri(answer: (cmd: string, args: unknown) => unknown = () => null) {
  const calls: [string, unknown][] = [];
  const callbacks = new Map<number, (m: unknown) => void>();
  let ids = 0;
  const internals = {
    invoke: async (cmd: string, args?: unknown) => {
      calls.push([cmd, args]);
      return answer(cmd, args);
    },
    transformCallback: (cb: (m: unknown) => void) => {
      callbacks.set(++ids, cb);
      return ids;
    },
    unregisterCallback: (id: number) => void callbacks.delete(id),
  };
  return { w: { __TAURI_INTERNALS__: internals }, calls, callbacks };
}

/** The app's `window.hydroPushClick` as Android injects it: the page posts, native answers on `onmessage`. */
function fakeBridge() {
  const posted: string[] = [];
  const bridge: { postMessage: (m: string) => void; onmessage: ((e: { data: string }) => void) | null } = {
    postMessage: (m) => void posted.push(m),
    onmessage: null,
  };
  return { bridge, posted };
}

test("a tapped push opens its machine and console, in the plugin's shape or in the bridge's", () => {
  assert.deepEqual(clickTarget({ id: -1, data }, paired), { machine: "aa", console: data.console_id }, "the notifications plugin");
  assert.deepEqual(clickTarget(data, paired), { machine: "aa", console: data.console_id }, "hydroPushClick's own message");
  assert.deepEqual(
    clickTarget({ consoleId: data.console_id, spaceId: "s-1", deviceId: "aa" }, paired),
    { machine: "aa", console: data.console_id },
    "camelCase, as an intent extra may be read in another case",
  );
  assert.deepEqual(clickTarget({ data: { console_id: `  ${data.console_id}  `, device_id: " aa " } }, paired), {
    machine: "aa",
    console: data.console_id,
  });
});

test("a tap that names no paired machine or no console opens nothing", () => {
  assert.equal(clickTarget({ data: { ...data, device_id: "zz" } }, paired), null, "a machine no longer paired");
  assert.equal(clickTarget({ data: { console_id: data.console_id } }, paired), null, "no machine");
  assert.equal(clickTarget({ data: { device_id: "aa" } }, paired), null, "no console");
  assert.equal(clickTarget({ console_id: "../x y", device_id: "aa" }, paired), null, "not a console id");
  assert.equal(clickTarget({ console_id: "", device_id: "aa" }, paired), null, "an empty console id");
  assert.equal(clickTarget({}, paired), null);
  assert.equal(clickTarget(null, paired), null);
  assert.equal(clickTarget({ id: 3 }, paired), null, "the plugin's id alone says nothing");
});

test("the bridge's message is JSON and nothing else opens a console", () => {
  assert.deepEqual(bridgeClick(JSON.stringify(data), paired), { machine: "aa", console: data.console_id });
  assert.equal(bridgeClick(JSON.stringify({ ready: true }), paired), null, "the page connecting is not a tap");
  assert.equal(bridgeClick("{ not json", paired), null);
  assert.equal(bridgeClick("", paired), null);
  assert.equal(bridgeClick(null, paired), null);
  assert.equal(pushClicks(fakeTauri().w), null, "a browser or the desktop app has no bridge");
  const { bridge } = fakeBridge();
  assert.equal(pushClicks({ hydroPushClick: bridge }), bridge);
});

test("the app's notification offers a View console action that names its own console", () => {
  assert.deepEqual(consoleActions(), [{ id: VIEW_CONSOLE, actions: [{ id: VIEW_CONSOLE_ACTION, title: "View console" }] }]);
  const n = pushNotice({ source: "push", title: "Pi finished", body: "Done", extra: data });
  assert.deepEqual(n!.options.extra, data, "the tap and the action carry the same console");
  assert.equal(pushNotice({ source: "local", title: "x", extra: data }), null, "our own notification never loops");
});

test("the app's start registers the action and opens the console a bridge message names, cold start included", async () => {
  const t = fakeTauri((cmd) => (cmd === "plugin:notifications|register_for_push_notifications" ? "tok" : null));
  const { bridge, posted } = fakeBridge();
  const opened: [string, string][] = [];
  const app = start({ ...t.w, hydroPushClick: bridge }, store(), {
    paired: () => paired,
    open: (m, c) => void opened.push([m, c]),
    push: () => {},
    api: async () => {},
  });
  await app.ready;
  assert.deepEqual(posted, [JSON.stringify({ ready: true })], "the page asks for the click that launched the app");
  const actions = t.calls.find(([c]) => c === "plugin:notifications|register_action_types");
  assert.ok(actions, "the View console action is registered before a notification is shown");
  assert.deepEqual(actions![1], { types: consoleActions() });
  assert.deepEqual(posted, [JSON.stringify({ ready: true })], "the page asks for the click that launched the app");
  // A foreground push becomes a notification with the action, on the same data a tap opens.
  const channel = t.callbacks.get(
    Number(
      (t.calls.find(([c, a]) => c === "plugin:notifications|register_listener" && (a as { event: string }).event === "notification")![1] as {
        handler: string;
      }).handler.slice("__CHANNEL__:".length),
    ),
  )!;
  channel({ message: { source: "push", title: "Pi finished", body: "Done", extra: data }, index: 0 });
  await new Promise((r) => setTimeout(r, 0));
  const shown = t.calls.find(([c]) => c === "plugin:notifications|notify")![1] as { options: { actionTypeId: string; extra: unknown } };
  assert.equal(shown.options.actionTypeId, VIEW_CONSOLE, "the action type the plugin registered");
  assert.deepEqual(shown.options.extra, data, "so the action and the tap carry the same console");

  bridge.onmessage!({ data: JSON.stringify(data) });
  assert.deepEqual(opened, [["aa", data.console_id]]);
  bridge.onmessage!({ data: JSON.stringify({ ready: true }) });
  bridge.onmessage!({ data: "not json" });
  assert.deepEqual(opened, [["aa", data.console_id]], "nothing else opens a console");
});

test("the notifications plugin's own click still opens its console through start", async () => {
  const t = fakeTauri((cmd) => (cmd === "plugin:notifications|register_for_push_notifications" ? "tok" : null));
  const opened: [string, string][] = [];
  const app = start(t.w, store(), { paired: () => paired, open: (m, c) => void opened.push([m, c]), push: () => {}, api: async () => {} });
  await app.ready;
  const reg = t.calls.find(([c, a]) => c === "plugin:notifications|register_listener" && (a as { event: string }).event === "notificationClicked");
  const fire = t.callbacks.get(Number((reg![1] as { handler: string }).handler.slice("__CHANNEL__:".length)))!;
  assert.deepEqual(t.calls.find(([c]) => c === "plugin:notifications|set_click_listener_active")![1], { active: true });
  fire({ message: { id: -1, data }, index: 0 });
  assert.deepEqual(opened, [["aa", data.console_id]]);
});
