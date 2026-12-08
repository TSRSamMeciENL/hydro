// The Android app (phase 13): how the page knows it runs there, its paired-only home, the native IPC and listener
// helpers, push token sync per machine, what a notification click opens, and the Alerts list.
import { test } from "node:test";
import assert from "node:assert/strict";
import { desktopClient, mobileClient, tauriInvoke } from "../src/lib/events.ts";
import { currentMachine, machineList, pairedMachine, type PairedEntry } from "../src/lib/machines.ts";
import { appLabel } from "../src/lib/pairing.ts";
import { home, loadNav, saveNav } from "../src/lib/mobile.ts";
import { clickTarget, forgetPush, listen, loadSent, pushNotice, start, syncPush } from "../src/lib/native.ts";
import { addAlert, clearAlerts, loadAlerts, recordAlert, type Alert } from "../src/lib/alerts.ts";

function store(initial: Record<string, string> = {}) {
  const data = new Map(Object.entries(initial));
  return { data, getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v), removeItem: (k: string) => void data.delete(k) };
}

/** A stand-in for what Tauri injects: records invokes, hands out callback ids and lets the test fire them. */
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

const entry = (id: string, url = `http://100.64.0.${id.length}:7420`): PairedEntry => ({ url, device_id: id, key: `key-${id}`, name: id });

test("inside the Android app (tauri.localhost with Tauri's IPC) the page is the mobile app, remembered for the session", () => {
  const s = store();
  const { w } = fakeTauri();
  assert.equal(mobileClient({ hostname: "tauri.localhost" }, w, s), true);
  assert.equal(s.data.get("hydro.client"), "mobile");
  assert.equal(mobileClient({ hostname: "tauri.localhost" }, {}, s), true, "a reload before the IPC is up stays the app");
  assert.equal(desktopClient(new URL("http://tauri.localhost/"), s).desktop, false, "the app is not the desktop app");
});

test("a browser, or tauri.localhost without Tauri's IPC, is not the mobile app and saves nothing", () => {
  const s = store();
  assert.equal(mobileClient({ hostname: "100.64.0.5" }, fakeTauri().w, s), false, "the desktop app loads hydrod's own address");
  assert.equal(mobileClient({ hostname: "tauri.localhost" }, {}, s), false);
  assert.equal(mobileClient({ hostname: "192.168.1.5" }, {}, store({ "hydro.client": "mobile" })), false, "another page never inherits it");
  assert.equal(s.data.size, 0);
});

test("tauriInvoke passes the command's arguments through", async () => {
  const t = fakeTauri(() => "ok");
  const invoke = tauriInvoke(t.w)!;
  assert.equal(await invoke("plugin:barcode-scanner|scan", { formats: ["QR_CODE"] }), "ok");
  assert.deepEqual(t.calls, [["plugin:barcode-scanner|scan", { formats: ["QR_CODE"] }]]);
  assert.equal(tauriInvoke({}), null);
});

test("listen registers a channel with the plugin, delivers its messages in order, and removes it", async () => {
  const t = fakeTauri();
  const got: unknown[] = [];
  const stop = await listen(t.w, "notifications", "push-token", (p) => got.push(p));
  const [cmd, args] = t.calls[0] as [string, { event: string; handler: string }];
  assert.equal(cmd, "plugin:notifications|register_listener");
  assert.equal(args.event, "push-token");
  const id = Number(args.handler.replace("__CHANNEL__:", ""));
  assert.ok(args.handler.startsWith("__CHANNEL__:") && t.callbacks.has(id));
  const fire = t.callbacks.get(id)!;
  fire({ message: { token: "b" }, index: 1 });
  assert.deepEqual(got, [], "waits for message 0");
  fire({ message: { token: "a" }, index: 0 });
  fire({ end: true, index: 2 });
  assert.deepEqual(got, [{ token: "a" }, { token: "b" }]);
  await stop();
  assert.deepEqual(t.calls[1], ["plugin:notifications|remove_listener", { event: "push-token", channelId: id }]);
  assert.equal(t.callbacks.has(id), false);
});

test("listen outside the app fails instead of pretending", async () => {
  await assert.rejects(listen({}, "notifications", "notification", () => {}));
});

test("the app's home lists only the paired machines; a browser still starts with the machine serving it", () => {
  const paired = [pairedMachine(entry("aa"), null), pairedMachine(entry("bbb"), null)];
  assert.deepEqual(machineList(null, paired).map((m) => m.id), ["aa", "bbb"]);
  assert.deepEqual(machineList(null, []), []);
  const me = currentMachine(null, { hostname: "pc", origin: "http://pc:7420" });
  assert.deepEqual(machineList(me, paired).map((m) => m.id), ["local", "aa", "bbb"]);
});

test("the app links as \"Hydro app\" on its Android version", () => {
  assert.deepEqual(appLabel("Mozilla/5.0 (Linux; Android 14; Pixel 8 Build/AP2A; wv) AppleWebKit/537.36 Chrome/131.0 Mobile Safari/537.36"), {
    name: "App de Hydro",
    platform: "Android 14 · app",
  });
  assert.deepEqual(appLabel("Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36"), { name: "App de Hydro", platform: "Android 10 · app" });
  assert.deepEqual(appLabel("Mozilla/5.0 (X11; Linux x86_64)"), { name: "App de Hydro", platform: "Android · app" });
});

test("Alerts replaces Processes in the phone's bottom navigation; an old saved Processes starts on machines", () => {
  const s = store();
  saveNav(s, home("alerts"));
  assert.deepEqual(loadNav(s), home("alerts"));
  assert.deepEqual(loadNav(store({ "hydro.mobile": '{"screen":"home","section":"processes"}' })), home());
});

test("the push token goes to every paired machine that does not have it yet, each with its own key", async () => {
  const s = store();
  const puts: [string, string][] = [];
  const put = async (key: string, token: string) => void puts.push([key, token]);
  const list = [entry("aa"), entry("bbb")];
  await syncPush(list, "tok-1", s, new Set(), put);
  assert.deepEqual(puts, [["key-aa", "tok-1"], ["key-bbb", "tok-1"]]);
  assert.deepEqual(loadSent(s), { aa: "tok-1", bbb: "tok-1" });
  puts.length = 0;
  await syncPush(list, "tok-1", s, new Set(), put);
  assert.deepEqual(puts, [], "already sent: nothing to do");
});

test("a new token is sent again everywhere; a machine that fails keeps waiting and is not retried this round", async () => {
  const s = store({ "hydro.push": JSON.stringify({ aa: "tok-1", bbb: "tok-1" }) });
  const puts: string[] = [];
  const skip = new Set<string>();
  const put = async (key: string) => {
    puts.push(key);
    if (key === "key-bbb") throw new Error("No se puede llegar a hydrod");
  };
  await syncPush([entry("aa"), entry("bbb")], "tok-2", s, skip, put);
  assert.deepEqual(puts, ["key-aa", "key-bbb"]);
  assert.deepEqual(loadSent(s), { aa: "tok-2", bbb: "tok-1" }, "bbb still has the old one");
  assert.deepEqual([...skip], ["bbb"]);
  await syncPush([entry("aa"), entry("bbb")], "tok-2", s, skip, put);
  assert.equal(puts.length, 2, "bbb waits for the next start, link or token");
  await syncPush([entry("aa"), entry("bbb")], "tok-2", s, new Set(), async () => {});
  assert.deepEqual(loadSent(s), { aa: "tok-2", bbb: "tok-2" });
});

test("machines no longer paired drop out of what was sent", async () => {
  const s = store({ "hydro.push": JSON.stringify({ aa: "tok", gone: "tok" }) });
  await syncPush([entry("aa")], "tok", s, new Set(), async () => assert.fail("nothing to send"));
  assert.deepEqual(loadSent(s), { aa: "tok" });
  assert.deepEqual(loadSent(store({ "hydro.push": "{" })), {});
});

test("forgetting a machine removes its push token there first, even when it cannot be reached", async () => {
  const s = store({ "hydro.push": JSON.stringify({ aa: "tok", bbb: "tok" }) });
  const dels: string[] = [];
  await forgetPush(entry("aa"), s, async (key) => void dels.push(key));
  assert.deepEqual(dels, ["key-aa"]);
  assert.deepEqual(loadSent(s), { bbb: "tok" });
  await forgetPush(entry("bbb"), s, async () => {
    throw new Error("offline");
  });
  assert.deepEqual(loadSent(s), {});
});

test("a notification click opens its machine and console, only for a paired machine", () => {
  const paired = [entry("aa")];
  assert.deepEqual(clickTarget({ id: -1, data: { console_id: "c-1", space_id: "s1", device_id: "aa" } }, paired), { machine: "aa", console: "c-1" });
  assert.equal(clickTarget({ id: -1, data: { console_id: "c-1", device_id: "zz" } }, paired), null, "forgotten machine");
  assert.equal(clickTarget({ id: 3, data: { console_id: "../x y", device_id: "aa" } }, paired), null, "not a console id");
  assert.equal(clickTarget({ id: 3 }, paired), null);
  assert.equal(clickTarget(null, paired), null);
});

test("a push that arrives while the app is open becomes a system notification on the agents channel; local ones do not", () => {
  const data = { console_id: "c-1", space_id: "s1", device_id: "aa" };
  const n = pushNotice({ source: "push", id: 5, title: "Pi finished in hydro", body: "Done", extra: data });
  assert.deepEqual(n, {
    options: { id: n!.options.id, title: "Pi finished in hydro", body: "Done", channelId: "agents", autoCancel: true, extra: data, actionTypeId: "hydro-console" },
  });
  assert.equal(n!.options.id, pushNotice({ source: "push", title: "Again", extra: data })!.options.id, "one per console: the next replaces it");
  assert.ok(Number.isInteger(n!.options.id) && n!.options.id > 0 && n!.options.id < 2 ** 31);
  assert.equal(pushNotice({ source: "local", title: "x", extra: data }), null, "our own notification must not loop");
  assert.equal(pushNotice({ source: "push", extra: data }), null, "nothing to say");
});

const alert = (console_id: string, at: number, machine = "aa"): Alert => ({ machine, console_id, space_id: "s1", kind: "pi", title: `t-${console_id}`, body: "b", at });

test("alerts are kept newest first, at most 50", () => {
  let list: Alert[] = [];
  for (let i = 0; i < 55; i++) list = addAlert(list, alert(`c${i}`, i));
  assert.equal(list.length, 50);
  assert.equal(list[0].console_id, "c54");
  assert.equal(list.at(-1)!.console_id, "c5");
});

test("alerts are saved on the device and survive a reload; unreadable ones start empty; clearing empties them", () => {
  const s = store();
  recordAlert(s, alert("c1", 1));
  const list = recordAlert(s, alert("c2", 2, "local"));
  assert.deepEqual(list.map((a) => a.console_id), ["c2", "c1"]);
  assert.deepEqual(loadAlerts(s), list);
  assert.deepEqual(loadAlerts(store({ "hydro.alerts": "[{\"machine\":1}]" })), []);
  assert.deepEqual(loadAlerts(store({ "hydro.alerts": "{" })), []);
  clearAlerts(s);
  assert.deepEqual(loadAlerts(s), []);
});

test("the app's start: token to every paired machine, a new token re-sent, foreground pushes notify, a tap opens its console", async () => {
  const t = fakeTauri((cmd) => (cmd === "plugin:notifications|register_for_push_notifications" ? "tok-1" : null));
  const s = store();
  const puts: [string, string][] = [];
  const opened: [string, string][] = [];
  const states: boolean[] = [];
  const paired = [entry("aa")];
  const app = start(t.w, s, {
    paired: () => paired,
    open: (m, c) => void opened.push([m, c]),
    push: (on) => void states.push(on),
    api: async (key, method, path, body) => {
      assert.deepEqual([method, path], ["PUT", "/devices/self/push"]);
      puts.push([key, (body as { token: string }).token]);
    },
  });
  await app.ready;
  assert.deepEqual(states, [true]);
  assert.deepEqual(puts, [["key-aa", "tok-1"]]);
  const channel = (event: string) => {
    const reg = t.calls.find(([c, a]) => c === "plugin:notifications|register_listener" && (a as { event: string }).event === event);
    return t.callbacks.get(Number((reg![1] as { handler: string }).handler.slice("__CHANNEL__:".length)))!;
  };
  const clickAt = t.calls.findIndex(([c, a]) => c === "plugin:notifications|register_listener" && (a as { event: string }).event === "notificationClicked");
  const activeAt = t.calls.findIndex(([c]) => c === "plugin:notifications|set_click_listener_active");
  assert.ok(clickAt >= 0 && activeAt > clickAt, "the click listener is up before a cold-start click is asked for");
  assert.deepEqual(t.calls[activeAt][1], { active: true });

  channel("push-token")({ message: { token: "tok-2" }, index: 0 });
  await app.ready;
  await new Promise((r) => setTimeout(r, 0));
  assert.deepEqual(puts.at(-1), ["key-aa", "tok-2"]);

  const data = { console_id: "c-1", space_id: "s1", device_id: "aa" };
  channel("notification")({ message: { source: "push", title: "Pi finished", body: "Done", extra: data }, index: 0 });
  const notify = t.calls.find(([c]) => c === "plugin:notifications|notify");
  assert.equal((notify![1] as { options: { channelId: string } }).options.channelId, "agents");

  channel("notificationClicked")({ message: { id: -1, data }, index: 0 });
  assert.deepEqual(opened, [["aa", "c-1"]]);
});

test("the app forgets a machine only after asking it to stop pushing to this phone", async () => {
  const t = fakeTauri((cmd) => (cmd === "plugin:notifications|register_for_push_notifications" ? "tok" : null));
  const s = store();
  const calls: string[] = [];
  const app = start(t.w, s, { paired: () => [entry("aa")], open: () => {}, push: () => {}, api: async (key, method, path) => void calls.push(`${method} ${path} ${key}`) });
  await app.ready;
  await app.forget(entry("aa"));
  assert.deepEqual(calls, ["PUT /devices/self/push key-aa", "DELETE /devices/self/push key-aa"]);
  assert.deepEqual(loadSent(s), {});
});

test("the app's start with notifications denied: Settings learns it and nothing is sent", async () => {
  const t = fakeTauri((cmd) => {
    if (cmd === "plugin:notifications|register_for_push_notifications") throw new Error("Notification permissions not granted");
    return null;
  });
  const states: boolean[] = [];
  const app = start(t.w, store(), { paired: () => [entry("aa")], open: () => {}, push: (on) => void states.push(on), api: async () => assert.fail("no token") });
  await app.ready;
  assert.deepEqual(states, [false]);
});
