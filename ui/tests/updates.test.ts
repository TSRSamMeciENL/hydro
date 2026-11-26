// In-app updates (odd/tasks/updates.md S3, S6, S7): the status's x.y.z compare, which section state and action the UI
// offers, the start notice and the phone app notice, the 3 s poll rule while signing in or installing, and the
// dismissed version in localStorage.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  appVersion,
  compareVersions,
  dismissedVersion,
  dismissUpdate,
  DISMISSED_KEY,
  phoneDownload,
  phoneUpdate,
  POLL_MS,
  shouldNotify,
  shouldPoll,
  updatesView,
  type UpdateStatus,
} from "../src/lib/updates.ts";

function store(initial: Record<string, string> = {}) {
  const data = new Map(Object.entries(initial));
  return { data, getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v) };
}

const status = (over: Partial<UpdateStatus> = {}): UpdateStatus => ({ current: "0.1.2", access: "granted", available: false, ...over });

test("compareVersions compares x.y.z numerically, not as text, and allows a leading v", () => {
  assert.equal(compareVersions("0.1.10", "0.1.9"), 1, "10 is newer than 9, not older");
  assert.equal(compareVersions("0.1.9", "0.1.10"), -1);
  assert.equal(compareVersions("0.2.0", "0.1.99"), 1);
  assert.equal(compareVersions("1.0.0", "0.99.99"), 1);
  assert.equal(compareVersions("0.1.2", "0.1.2"), 0);
  assert.equal(compareVersions("v0.1.2", "0.1.2"), 0, "the release tags carry a v");
  assert.equal(compareVersions("V1.2.3", "v1.2.3"), 0);
  assert.equal(compareVersions("0.2", "0.2.0"), 0, "missing parts are zero");
  assert.equal(compareVersions("0.1.2-beta", "0.1.2"), 0);
  assert.equal(compareVersions("", "0.0.1"), -1);
});

test("a daemon without the updates routes shows no Updates section at all", () => {
  const view = updatesView(null, "owner");
  assert.equal(view.state, "unsupported");
  assert.equal(view.action, null);
  assert.equal(view.link, null);
  assert.equal(updatesView(null, "device").state, "unsupported");
});

test("signed out: the owner signs in with GitHub, a device key's client only sees that the PC is signed out", () => {
  const out = status({ access: "unknown", account: null });
  assert.deepEqual(updatesView(out, "owner"), { state: "signed_out", readOnly: false, action: "sign_in", label: "Get updates", link: null });
  assert.deepEqual(updatesView(out, "device"), { state: "signed_out", readOnly: true, action: null, label: "", link: null });
});

test("while the device flow runs the section shows the code's page and offers nothing else", () => {
  const signIn = status({ access: "unknown", account: null, sign_in: { user_code: "ABCD-1234", verification_uri: "https://github.com/login/device", expires_at: "2025-01-01T00:05:00Z" } });
  const owner = updatesView(signIn, "owner");
  assert.equal(owner.state, "signing_in");
  assert.equal(owner.action, null);
  assert.deepEqual(owner.link, { label: "Open GitHub", url: "https://github.com/login/device" });
  assert.equal(updatesView(signIn, "device").state, "signed_out", "devices never get the code");
});

test("no access yet: Request access; requested: waiting, with the issue; invited: accept, then check again", () => {
  assert.deepEqual(updatesView(status({ access: "none" }), "owner"), { state: "none", readOnly: false, action: "request", label: "Request access", link: null });

  const requested = updatesView(status({ access: "requested", request_url: "https://github.com/Hydro-APP/access/issues/3" }), "owner");
  assert.equal(requested.state, "requested");
  assert.equal(requested.action, null);
  assert.deepEqual(requested.link, { label: "View the request", url: "https://github.com/Hydro-APP/access/issues/3" });

  const invited = updatesView(status({ access: "invited", invitation_url: "https://github.com/Hydro-APP/hydro/invitations" }), "owner");
  assert.equal(invited.state, "invited");
  assert.equal(invited.action, "check");
  assert.equal(invited.label, "Check again");
  assert.deepEqual(invited.link, { label: "Accept the invitation", url: "https://github.com/Hydro-APP/hydro/invitations" });

  assert.equal(updatesView(status({ access: "requested" }), "owner").link, null, "no link without the URL");
});

test("granted: Check now, or Install with the release notes when a newer release exists", () => {
  const granted = updatesView(status({ latest: { version: "0.1.2", published_at: "2025-01-01T00:00:00Z" } }), "owner");
  assert.equal(granted.state, "granted");
  assert.equal(granted.action, "check");
  assert.equal(granted.label, "Check now");
  assert.equal(granted.link, null);

  const available = updatesView(
    status({ available: true, latest: { version: "0.1.3", published_at: "2025-01-01T00:00:00Z", notes_url: "https://github.com/Hydro-APP/hydro/releases/tag/v0.1.3" } }),
    "owner",
  );
  assert.equal(available.action, "install");
  assert.equal(available.label, "Install");
  assert.deepEqual(available.link, { label: "Release notes", url: "https://github.com/Hydro-APP/hydro/releases/tag/v0.1.3" });

  const noNotes = updatesView(status({ available: true, latest: { version: "0.1.3" } }), "owner");
  assert.equal(noNotes.action, "install");
  assert.equal(noNotes.link, null);
});

test("a device key's client (the phone) is read-only: it shows the PC's state and never offers sign-in, request or install", () => {
  for (const access of ["none", "requested", "invited", "granted"] as const) {
    const view = updatesView(status({ access, available: true, latest: { version: "0.1.3", notes_url: "https://github.com/Hydro-APP/hydro/releases/tag/v0.1.3" }, request_url: "https://github.com/Hydro-APP/access/issues/3" }), "device");
    assert.equal(view.readOnly, true);
    assert.equal(view.action, null, `${access} must not offer an action`);
    assert.equal(view.label, "");
    assert.equal(view.link, null, `${access} must not offer a link`);
    assert.equal(view.state, access === "none" ? "none" : access);
  }
});

test("the start notice appears only for an available release this version was not dismissed for", () => {
  const available = status({ available: true, latest: { version: "0.1.3" } });
  assert.equal(shouldNotify(available, null), true);
  assert.equal(shouldNotify(available, "0.1.3"), false, "Not now hides it for this version");
  assert.equal(shouldNotify(available, "0.1.2"), true, "a newer one shows again");
  assert.equal(shouldNotify(status({ latest: { version: "0.1.3" } }), null), false, "nothing to tell when not available");
  assert.equal(shouldNotify(status({ available: true }), null), false, "no release, no notice");
  assert.equal(shouldNotify(null, null), false);
});

test("Not now keeps the version in localStorage under hydro.updateDismissed", () => {
  const s = store();
  assert.equal(DISMISSED_KEY, "hydro.updateDismissed");
  assert.equal(dismissedVersion(s), null);
  dismissUpdate(s, "0.1.3");
  assert.equal(s.data.get("hydro.updateDismissed"), "0.1.3");
  assert.equal(dismissedVersion(s), "0.1.3");
});

test("the phone notices a newer release than the app it runs", () => {
  const latest = (version: string) => status({ latest: { version } });
  assert.equal(phoneUpdate(latest("0.1.3"), "0.1.2"), true);
  assert.equal(phoneUpdate(latest("v0.1.10"), "0.1.9"), true);
  assert.equal(phoneUpdate(latest("0.1.2"), "0.1.2"), false);
  assert.equal(phoneUpdate(latest("0.1.1"), "0.1.2"), false);
  assert.equal(phoneUpdate(latest("0.1.3"), null), false, "without its own version it cannot tell");
  assert.equal(phoneUpdate(latest("0.1.3"), ""), false);
  assert.equal(phoneUpdate(status({ available: true }), "0.1.2"), false, "nothing published, no notice");
  assert.equal(phoneUpdate(null, "0.1.2"), false);
});

test("the section polls every 3 s while signing in or installing, and stops otherwise", () => {
  assert.equal(POLL_MS, 3000);
  assert.equal(shouldPoll(status({ access: "unknown", sign_in: { user_code: "ABCD-1234", verification_uri: "https://github.com/login/device", expires_at: "x" } })), true);
  for (const state of ["downloading", "verifying", "launching"] as const) assert.equal(shouldPoll(status({ install: { state } })), true, state);
  assert.equal(shouldPoll(status({ install: { state: "failed", error: "the checksum did not match" } })), false);
  assert.equal(shouldPoll(status()), false);
  assert.equal(shouldPoll(null), false);
});

test("the phone downloads the APK asset directly, and falls back to the release notes when the release has none", () => {
  const apk = "https://github.com/Hydro-APP/hydro/releases/download/v0.1.3/hydro-0.1.3.apk";
  const notes = "https://github.com/Hydro-APP/hydro/releases/tag/v0.1.3";
  assert.deepEqual(phoneDownload({ apk_url: apk, notes_url: notes }), { label: "Download APK", url: apk }, "the APK asset wins over the notes page");
  assert.deepEqual(phoneDownload({ notes_url: notes }), { label: "Release notes", url: notes }, "no asset in that release: the notes page");
  assert.deepEqual(phoneDownload({ apk_url: "", notes_url: notes }), { label: "Release notes", url: notes }, "an empty URL is no URL");
  assert.equal(phoneDownload({ notes_url: "" }), null, "nothing to open");
  assert.equal(phoneDownload({}), null);
  assert.equal(phoneDownload(null), null);
  assert.equal(phoneDownload(undefined), null);
});

test("the app's own version comes from Tauri's app module, and null where there is no IPC", async () => {
  const calls: string[] = [];
  const w = { __TAURI_INTERNALS__: { invoke: async (cmd: string) => (calls.push(cmd), "0.1.2") } };
  assert.equal(await appVersion(w), "0.1.2");
  assert.deepEqual(calls, ["plugin:app|version"]);
  assert.equal(await appVersion({ __TAURI_INTERNALS__: { invoke: async () => { throw new Error("app.version not allowed"); } } }), null, "a refused permission is no version, not a crash");
  assert.equal(await appVersion({ __TAURI_INTERNALS__: { invoke: async () => 7 } }), null);
  assert.equal(await appVersion({}), null, "a browser");
  assert.equal(await appVersion(null), null);
});
