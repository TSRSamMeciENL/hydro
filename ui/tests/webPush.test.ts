// odd/tasks/browser-phone.md T4 (S1, S3 D): the switch in Ajustes subscribes this browser to the notifications hydrod
// already pushes to a phone's app. Everything a test can decide — whether this browser can subscribe at all, the copy
// of every state, what enabling, disabling and re-syncing do to the browser's subscription, to localStorage and to the
// daemon — is pure here, so it is pinned without a browser; the service worker itself is in pwaAssets.test.ts.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  STORAGE_KEY,
  applicationServerKey,
  browserFrom,
  disable,
  enable,
  loadSaved,
  resync,
  serverFrom,
  testCopy,
  webPushCopy,
  webPushState,
  type Browser,
  type BrowserSub,
  type Env,
  type Server,
  type Store,
} from "../src/lib/webPush.ts";

// A real VAPID public key: an uncompressed P-256 point (65 bytes) as base64url, which is what hydrod answers.
const KEY =
  "BAoRGB8mLTQ7QklQV15lbHN6gYiPlp2kq7K5wMfO1dzj6vH4_wYNFBsiKTA3PkVMU1phaG92fYSLkpmgp661vMM";
// A second key of the same shape, for the rotation case.
const ROTATED =
  "BA4bKDVCT1xpdoOQnaq3xNHe6_gFEh8sOUZTYG16h5ShrrvI1eLv_AkWIzA9SldkcX6LmKWyv8zZ5vMADRonNEE";

/** A page that can subscribe: https, a worker, PushManager, Notification, permission still undecided, a device key. */
const ENV: Env = {
  app: false,
  secure: true,
  serviceWorker: true,
  pushManager: true,
  notification: true,
  permission: "default",
  ios: false,
  standalone: false,
  owner: false,
  subscribed: false,
};

const store = (init: Record<string, string> = {}): Store & { data: Map<string, string> } => {
  const data = new Map(Object.entries(init));
  return {
    data,
    getItem: (k) => data.get(k) ?? null,
    setItem: (k, v) => void data.set(k, v),
    removeItem: (k) => void data.delete(k),
  };
};

test("neither Tauri app offers the switch, and a phone browser without the APIs cannot subscribe", () => {
  assert.equal(webPushState({ ...ENV, app: true }), "app", "the apps have native notifications");
  for (const field of ["secure", "serviceWorker", "pushManager", "notification"] as const) {
    assert.equal(webPushState({ ...ENV, [field]: false }), "unsupported", field);
  }
  assert.equal(webPushState(ENV), "off");
  assert.equal(webPushState({ ...ENV, permission: "granted" }), "off", "granted but nothing subscribed yet");
  assert.equal(webPushState({ ...ENV, permission: "granted", subscribed: true }), "on");
  assert.equal(webPushState({ ...ENV, subscribed: true }), "off", "a subscription without the permission cannot exist");
});

test("on iPhone the install comes first, because iPadOS and iOS expose Web Push only there", () => {
  assert.equal(webPushState({ ...ENV, ios: true, standalone: false }), "install");
  assert.equal(webPushState({ ...ENV, ios: true, standalone: false, pushManager: false }), "install", "the reason is the install, not the API");
  assert.equal(webPushState({ ...ENV, ios: true, standalone: true }), "off");
});

test("the owner token cannot subscribe, and a denied permission says how to come back", () => {
  assert.equal(webPushState({ ...ENV, owner: true }), "owner");
  assert.equal(webPushState({ ...ENV, permission: "denied" }), "denied");
  assert.equal(webPushState({ ...ENV, owner: true, permission: "denied" }), "owner", "the session is the first thing to fix");
});

test("every state has its Spanish title and its explanation, and only the two live ones offer the switch", () => {
  const states = ["install", "unsupported", "owner", "denied", "on", "off"] as const;
  const titles = new Set<string>();
  for (const state of states) {
    const copy = webPushCopy(state);
    assert.ok(copy.title.length > 3, state);
    assert.ok(copy.hint.length > 20, `${state} explains itself`);
    titles.add(copy.title);
    assert.equal(copy.toggle, state === "on" || state === "off", state);
    assert.equal(copy.on, state === "on", state);
  }
  assert.equal(titles.size, states.length, "no two states read the same");
  assert.equal(webPushCopy("install").title, "Instala Hydro en la pantalla de inicio primero");
  assert.match(webPushCopy("denied").hint, /permiso/i);
  assert.match(webPushCopy("owner").hint, /vincul/i);
  assert.equal(webPushCopy("app").toggle, false, "never rendered, but harmless if it were");
});

test("the VAPID key the daemon sends is decoded as the browser expects it", () => {
  const key = applicationServerKey(KEY);
  assert.ok(key instanceof Uint8Array);
  assert.equal(key.length, 65);
  assert.equal(key[0], 4, "an uncompressed P-256 point");
  assert.deepEqual([...applicationServerKey("AQAB")], [1, 0, 1], "base64url without padding");
  assert.deepEqual([...applicationServerKey("-_8")], [0xfb, 0xff], "its two symbols");
  for (const bad of ["", " ", "no es base64url", "A", "AQ="]) {
    assert.throws(() => applicationServerKey(bad), /no es válida/, bad);
  }
});

/** A browser with the one subscription the test already has (or none), recording every call it gets. */
function fakeBrowser(init: { permission?: string; asked?: string; sub?: BrowserSub | null; next?: BrowserSub } = {}) {
  const calls: string[] = [];
  let sub = init.sub ?? null;
  const made = init.next ?? { endpoint: "https://web.push.apple.com/fresh", toJSON: () => ({ endpoint: "https://web.push.apple.com/fresh", keys: { p256dh: "p", auth: "a" } }), unsubscribe: () => Promise.resolve(true) };
  const browser: Browser = {
    get permission() {
      return init.permission ?? "default";
    },
    requestPermission: () => {
      calls.push("requestPermission");
      const answer = init.asked ?? "granted";
      init.permission = answer;
      return Promise.resolve(answer);
    },
    subscription: () => {
      calls.push("subscription");
      return Promise.resolve(sub);
    },
    subscribe: (key) => {
      calls.push(`subscribe:${key.length}`);
      sub = made;
      return Promise.resolve(made);
    },
    drop: (s) => {
      calls.push(`drop:${s.endpoint}`);
      sub = null;
      return Promise.resolve(true);
    },
  };
  return { browser, calls };
}

/** The daemon's three routes, recording what each was given. */
function fakeServer(init: { key?: string; fail?: boolean } = {}) {
  const saved: { endpoint: string; keys: { p256dh: string; auth: string } }[] = [];
  const forgotten: string[] = [];
  const server: Server = {
    key: () => (init.fail ? Promise.reject(new Error("error interno")) : Promise.resolve(init.key ?? KEY)),
    save: (sub) => (saved.push(sub), Promise.resolve()),
    forget: (endpoint) => (forgotten.push(endpoint), Promise.resolve()),
  };
  return { server, saved, forgotten };
}

const sub = (endpoint: string): BrowserSub => ({
  endpoint,
  toJSON: () => ({ endpoint, keys: { p256dh: "p256dh", auth: "auth" } }),
  unsubscribe: () => Promise.resolve(true),
});

test("enabling asks for the permission on that tap, subscribes with the daemon's key and posts what the browser made", async () => {
  const { browser, calls } = fakeBrowser({ next: sub("https://fcm.googleapis.com/x") });
  const { server, saved, forgotten } = fakeServer();
  const s = store();

  assert.equal(await enable(browser, server, s), "on");
  assert.deepEqual(calls, ["requestPermission", "subscribe:65"]);
  assert.deepEqual(saved, [{ endpoint: "https://fcm.googleapis.com/x", keys: { p256dh: "p256dh", auth: "auth" } }]);
  assert.deepEqual(forgotten, []);
  assert.deepEqual(loadSaved(s), { endpoint: "https://fcm.googleapis.com/x", key: KEY }, "so the next visit can compare");
  assert.ok(s.data.has(STORAGE_KEY));
});

test("a refused permission subscribes to nothing and stores nothing", async () => {
  for (const asked of ["denied", "default"]) {
    const { browser, calls } = fakeBrowser({ asked });
    const { server, saved } = fakeServer();
    const s = store();
    assert.equal(await enable(browser, server, s), asked === "denied" ? "denied" : "off");
    assert.deepEqual(calls, ["requestPermission"], asked);
    assert.deepEqual(saved, []);
    assert.equal(loadSaved(s), null);
  }
});

test("an already granted permission is not asked again", async () => {
  const { browser, calls } = fakeBrowser({ permission: "granted", next: sub("https://fcm.googleapis.com/x") });
  const { server } = fakeServer();
  assert.equal(await enable(browser, server, store()), "on");
  assert.deepEqual(calls, ["subscribe:65"]);
});

test("a subscription that replaces another one tells the daemon to stop pushing to the old browser", async () => {
  const { browser } = fakeBrowser({ permission: "granted", next: sub("https://fcm.googleapis.com/new") });
  const { server, saved, forgotten } = fakeServer();
  const s = store({ [STORAGE_KEY]: JSON.stringify({ endpoint: "https://fcm.googleapis.com/old", key: KEY }) });
  assert.equal(await enable(browser, server, s), "on");
  assert.deepEqual(saved.map((r) => r.endpoint), ["https://fcm.googleapis.com/new"]);
  assert.deepEqual(forgotten, ["https://fcm.googleapis.com/old"]);
});

test("disabling unsubscribes both sides: the daemon first, then the browser, and forgets the endpoint", async () => {
  const browser = fakeBrowser({ permission: "granted", sub: sub("https://fcm.googleapis.com/x") });
  const { server, forgotten } = fakeServer();
  const s = store({ [STORAGE_KEY]: JSON.stringify({ endpoint: "https://fcm.googleapis.com/x", key: KEY }) });
  assert.equal(await disable(browser.browser, server, s), "off");
  assert.deepEqual(forgotten, ["https://fcm.googleapis.com/x"]);
  assert.deepEqual(browser.calls, ["subscription", "drop:https://fcm.googleapis.com/x"]);
  assert.equal(loadSaved(s), null);
});

test("disabling a browser the daemon already forgot still clears this side", async () => {
  const browser = fakeBrowser({ permission: "granted", sub: sub("https://fcm.googleapis.com/x") });
  const { server } = fakeServer();
  const s = store();
  assert.equal(await disable(browser.browser, server, s), "off");
  assert.deepEqual(browser.calls, ["subscription", "drop:https://fcm.googleapis.com/x"]);
});

test("a daemon that refuses the unsubscribe leaves the subscription in place, so it can be tried again", async () => {
  const browser = fakeBrowser({ permission: "granted", sub: sub("https://fcm.googleapis.com/x") });
  const server: Server = { key: () => Promise.resolve(KEY), save: () => Promise.resolve(), forget: () => Promise.reject(new Error("error interno")) };
  const s = store({ [STORAGE_KEY]: JSON.stringify({ endpoint: "https://fcm.googleapis.com/x", key: KEY }) });
  await assert.rejects(disable(browser.browser, server, s), /error interno/);
  assert.deepEqual(browser.calls, ["subscription"], "the browser keeps its subscription");
  assert.deepEqual(loadSaved(s), { endpoint: "https://fcm.googleapis.com/x", key: KEY });
});

test("re-syncing sends a subscription this browser made on its own, and one it lost is dropped on the daemon", async () => {
  const { browser } = fakeBrowser({ permission: "granted", sub: sub("https://fcm.googleapis.com/x") });
  const { server, saved } = fakeServer();
  const s = store();
  assert.equal(await resync(browser, server, s), "sent");
  assert.deepEqual(saved.map((r) => r.endpoint), ["https://fcm.googleapis.com/x"]);
  assert.deepEqual(loadSaved(s), { endpoint: "https://fcm.googleapis.com/x", key: KEY });

  // Nothing changed since: no route is called at all.
  const again = fakeServer();
  assert.equal(await resync(browser, again.server, s), "unchanged");
  assert.deepEqual(again.saved, []);
  assert.deepEqual(again.forgotten, []);

  // The browser lost its subscription (site data cleared, the app reinstalled): the daemon forgets that endpoint.
  const gone = fakeBrowser({ permission: "granted", sub: null });
  const drop = fakeServer();
  assert.equal(await resync(gone.browser, drop.server, s), "dropped");
  assert.deepEqual(drop.forgotten, ["https://fcm.googleapis.com/x"]);
  assert.equal(loadSaved(s), null);

  // Nothing on either side: nothing to do.
  assert.equal(await resync(gone.browser, drop.server, s), "none");
});

test("a rotated VAPID key makes this browser subscribe again and the daemon save the new one", async () => {
  const fresh = sub("https://fcm.googleapis.com/new");
  const { browser, calls } = fakeBrowser({ permission: "granted", next: fresh, sub: sub("https://fcm.googleapis.com/old") });
  const { server, saved, forgotten } = fakeServer({ key: ROTATED });
  const s = store({ [STORAGE_KEY]: JSON.stringify({ endpoint: "https://fcm.googleapis.com/old", key: KEY }) });

  assert.equal(await resync(browser, server, s), "resynced");
  assert.deepEqual(calls, ["subscription", "subscribe:65"]);
  assert.deepEqual(saved.map((r) => r.endpoint), ["https://fcm.googleapis.com/new"]);
  assert.deepEqual(forgotten, ["https://fcm.googleapis.com/old"]);
  assert.deepEqual(loadSaved(s), { endpoint: "https://fcm.googleapis.com/new", key: ROTATED });
});

test("a subscription the browser made for another endpoint is re-sent before the old one is forgotten", async () => {
  const { browser } = fakeBrowser({ permission: "granted", sub: sub("https://updates.push.services.mozilla.com/new") });
  const { server, saved, forgotten } = fakeServer();
  const s = store({ [STORAGE_KEY]: JSON.stringify({ endpoint: "https://updates.push.services.mozilla.com/old", key: KEY }) });
  assert.equal(await resync(browser, server, s), "resynced");
  assert.deepEqual(saved.map((r) => r.endpoint), ["https://updates.push.services.mozilla.com/new"]);
  assert.deepEqual(forgotten, ["https://updates.push.services.mozilla.com/old"]);
});

test("a page whose worker is not ready yet still answers: no registration, no subscription", async () => {
  const browser = browserFrom(undefined, { permission: "granted", requestPermission: () => Promise.resolve("granted") });
  assert.equal(await browser.subscription(), null);
  await assert.rejects(browser.subscribe(new Uint8Array([4, 1, 2])), /no está activo/);
});

test("the browser adapter reads, makes and drops the subscription the worker registered", async () => {
  const made: unknown[] = [];
  const dropped: string[] = [];
  let current: BrowserSub | null = null;
  const ready = Promise.resolve({
    pushManager: {
      getSubscription: () => Promise.resolve(current),
      subscribe: (options: { userVisibleOnly: boolean; applicationServerKey: Uint8Array }) => {
        made.push(options);
        current = { ...sub("https://web.push.apple.com/x"), unsubscribe: () => (dropped.push("x"), Promise.resolve(true)) };
        return Promise.resolve(current);
      },
    },
  });
  const browser = browserFrom({ ready }, { permission: "default", requestPermission: () => Promise.resolve("granted") });
  assert.equal(browser.permission, "default");
  assert.equal(await browser.requestPermission(), "granted");
  assert.equal(await browser.subscription(), null);
  const made1 = await browser.subscribe(new Uint8Array([4, 1, 2]));
  assert.deepEqual(made, [{ userVisibleOnly: true, applicationServerKey: new Uint8Array([4, 1, 2]) }]);
  assert.equal(await browser.subscription(), made1);
  assert.equal(await browser.drop(made1), true);
  assert.deepEqual(dropped, ["x"], "turning the switch off also drops the browser's own subscription");
});

test("the daemon side is the three Web Push routes, nothing else", async () => {
  const calls: { token: string; method: string; path: string; body?: unknown }[] = [];
  const server = serverFrom("device-key", (token, method, path, body) => {
    calls.push({ token, method, path, body });
    return Promise.resolve(path === "/push/web/key" ? { key: KEY } : undefined) as Promise<never>;
  });
  assert.equal(await server.key(), KEY);
  await server.save({ endpoint: "https://fcm.googleapis.com/x", keys: { p256dh: "p", auth: "a" } });
  await server.forget("https://fcm.googleapis.com/x");
  assert.deepEqual(calls, [
    { token: "device-key", method: "GET", path: "/push/web/key", body: undefined },
    { token: "device-key", method: "POST", path: "/push/web", body: { endpoint: "https://fcm.googleapis.com/x", keys: { p256dh: "p", auth: "a" } } },
    { token: "device-key", method: "DELETE", path: "/push/web", body: { endpoint: "https://fcm.googleapis.com/x" } },
  ]);
});

test("a subscription the daemon refuses is dropped in the browser too, so the switch can be tried again", async () => {
  const { browser, calls } = fakeBrowser({ permission: "granted", next: sub("https://web.push.apple.com/refused") });
  const server: Server = { key: () => Promise.resolve(KEY), save: () => Promise.reject(new Error("error interno")), forget: () => Promise.resolve() };
  const s = store();
  await assert.rejects(enable(browser, server, s), /error interno/);
  // The owner token gets a 403, a daemon without room a 409: either way this browser keeps nothing it could not tell
  // the daemon about, or "off" would be unreachable from a permission already granted.
  assert.deepEqual(calls, ["subscribe:65", "drop:https://web.push.apple.com/refused"]);
  assert.equal(await browser.subscription(), null, "the browser's own subscription is gone");
  assert.equal(loadSaved(s), null, "and nothing is stored");
});

// Svelte files cannot be imported by node (ui-code.md), so the component's own decisions are read from its source, as
// ui/tests/fidelityPanels.test.ts does: the switch must be drawn again when the owner arrives late.
test("an owner never sees the switch: Ajustes works the state out again when the owner answers", () => {
  const component = readFileSync(new URL("../src/lib/WebPushSetting.svelte", import.meta.url), "utf8");
  // App.svelte only knows the token is the owner's after `GET /devices` answers, so a state computed once at mount
  // would offer the switch to the owner, whose POST the daemon answers with 403.
  assert.match(component, /const status = \$derived\(webPushState\(facts\(\)\)\)/, "the state is derived from the page's facts");
  assert.doesNotMatch(component, /\$state<State>\(webPushState/, "never worked out once and kept");
  assert.match(component, /owner,/, "the owner is one of those facts");
});

// N2 (browser-phone T4, a regression the independent verify found): `Notification.permission` is not a reactive fact
// of the page, so a state worked out only from it never moves after the prompt is answered — the row stayed
// "Desactivadas" instead of "Permiso denegado" until Ajustes was reopened. The permission is therefore kept in $state.
test("a denied prompt turns the row into 'Permiso denegado' without reopening Ajustes", () => {
  const component = readFileSync(new URL("../src/lib/WebPushSetting.svelte", import.meta.url), "utf8");
  /** The body of the first function starting with `signature`. */
  const bodyOf = (signature: RegExp) => component.match(signature)?.[1] ?? "";
  assert.match(component, /let permission = \$state[<(]/, "the permission the browser reports is kept in $state");
  const facts = bodyOf(/function facts\(\): Env \{([\s\S]*?)\n  \}/);
  assert.match(facts, /\bpermission,/, "the state is one of the page's facts");
  assert.doesNotMatch(facts, /Notification\.permission/, "never read live, where nothing recomputes the state");
  // Refreshed after the tap that may have answered the prompt, and when the page opens.
  assert.match(bodyOf(/async function toggle\(\) \{([\s\S]*?)\n  \}/), /permission = permissionNow\(\)/, "refreshed after enable/disable");
  assert.match(bodyOf(/onMount\(\(\) => \{([\s\S]*?)\n  \}\);/), /permission = permissionNow\(\)/, "refreshed on mount");
});

// browser-phone L15 (bug 3): an iPhone's browser subscribes (the endpoint is on `web.push.apple.com`) and still shows
// nothing, because APNs answers `403 {"reason":"BadJwtToken"}` for a VAPID subject it refuses and hydrod only logged it.
// "Enviar una prueba" makes that answer visible without a log, in Spanish, naming the service and its own reason.
test("a test notification is one call, and its result is Spanish and names the service and its own reason", async () => {
  const calls: { token: string; method: string; path: string; body?: unknown }[] = [];
  const reply = { browsers: [{ service: "apple", status: 403, reason: "BadJwtToken" }] };
  const server = serverFrom("device-key", (token, method, path, body) => {
    calls.push({ token, method, path, body });
    return Promise.resolve(reply) as Promise<never>;
  });
  assert.deepEqual(await server.test(), reply);
  assert.deepEqual(calls, [{ token: "device-key", method: "POST", path: "/push/web/test", body: undefined }]);

  // Every browser got it.
  assert.equal(testCopy({ browsers: [{ service: "apple", status: 201, reason: null }] }), "Enviada");
  assert.equal(
    testCopy({ browsers: [{ service: "apple", status: 201, reason: null }, { service: "fcm", status: 201, reason: null }] }),
    "Enviada",
  );
  // Apple refused the token: the reason is the one APNs gave, and it is the thing the user can report.
  assert.equal(
    testCopy({ browsers: [{ service: "apple", status: 403, reason: "BadJwtToken" }] }),
    "El servicio de Apple rechazó la notificación: BadJwtToken",
  );
  // One browser refused and another took it: the refusal is what the user needs to read.
  assert.equal(
    testCopy({ browsers: [{ service: "apple", status: 403, reason: "BadJwtToken" }, { service: "fcm", status: 201, reason: null }] }),
    "El servicio de Apple rechazó la notificación: BadJwtToken",
  );
  // A refusal without a reason still says which service and what it answered, and so does a 5xx.
  assert.equal(testCopy({ browsers: [{ service: "mozilla", status: 400, reason: null }] }), "El servicio de Mozilla respondió 400");
  assert.equal(testCopy({ browsers: [{ service: "windows", status: 503, reason: null }] }), "El servicio de Microsoft respondió 503");
  // A service that never answered (a timeout, a refused connection) is status 0, whatever placeholders its body carried:
  // the user reads that nothing came back from that service, not a status code.
  assert.equal(
    testCopy({ browsers: [{ service: "apple", status: 0, reason: "sin respuesta" }] }),
    "El servicio de Apple no respondió",
  );
  assert.equal(testCopy({ browsers: [{ service: "fcm", status: 0, reason: null }] }), "El servicio de Google no respondió");
  // One browser out of reach and another one fine: the one that did not answer is the news.
  assert.equal(
    testCopy({ browsers: [{ service: "apple", status: 0, reason: "sin respuesta" }, { service: "fcm", status: 201, reason: null }] }),
    "El servicio de Apple no respondió",
  );
  // A service that forgot the subscription (404/410, dropped by hydrod) tells the user how to get notifications again.
  for (const status of [404, 410]) {
    assert.equal(
      testCopy({ browsers: [{ service: "apple", status, reason: null }] }),
      "El servicio de Apple ya no conoce este navegador: desactiva y vuelve a activar las notificaciones",
    );
  }
  // A service this build does not know is still named as a push service, never as its endpoint.
  assert.equal(testCopy({ browsers: [{ service: "elsewhere", status: 429, reason: null }] }), "El servicio de notificaciones respondió 429");
});

test("Ajustes offers 'Enviar una prueba' while the switch is on, and shows what the push service answered", () => {
  const component = readFileSync(new URL("../src/lib/WebPushSetting.svelte", import.meta.url), "utf8");
  assert.match(component, /Enviar una prueba/, "the button is there");
  // Only where there is something to send to: the two live states.
  assert.match(component, /status === "on"[\s\S]{0,400}Enviar una prueba|copy\.on[\s\S]{0,400}Enviar una prueba/);
  assert.match(component, /server\.test\(\)/, "it asks the daemon for a test notification");
  assert.match(component, /testCopy\(/, "and shows the answer in Spanish");
});
