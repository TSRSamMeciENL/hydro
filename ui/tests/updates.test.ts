// In-app updates (odd/tasks/updates.md S3, S6, S7, and odd/tasks/hydro-floating.md S12 for the phone): the status's
// x.y.z compare, which section state and action the UI offers, the start notice and the phone app notice, the 3 s poll
// rule while signing in or installing, and the dismissed version in localStorage.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { externalUrl } from "../src/lib/externalLinks.ts";
import {
  appVersion,
  compareVersions,
  dismissedVersion,
  dismissUpdate,
  DISMISSED_KEY,
  installText,
  installWords,
  openExternal,
  phoneDownload,
  phoneUpdate,
  POLL_MS,
  shouldNotify,
  shouldPoll,
  UNKNOWN_ACCESS,
  updatesView,
  type ExternalAnchor,
  type ExternalDoc,
  type UpdateStatus,
} from "../src/lib/updates.ts";
import { errorText } from "../src/lib/api.ts";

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
  assert.deepEqual(updatesView(out, "owner"), { state: "signed_out", readOnly: false, action: "sign_in", label: "Obtener actualizaciones", link: null, canSignOut: false, error: null });
  assert.deepEqual(updatesView(out, "device"), { state: "signed_out", readOnly: true, action: null, label: "", link: null, canSignOut: false, error: null });
});

test("signed in but the check could not read the access: the account, the reason, Check again and Sign out, never Get updates", () => {
  const why = "GitHub sent an unreadable list for Hydro-APP/access";
  const unknown = status({ access: "unknown", account: { login: "octo" }, error: why });
  assert.deepEqual(updatesView(unknown, "owner"), {
    state: "signed_in_unknown",
    readOnly: false,
    action: "check",
    label: "Comprobar de nuevo",
    link: null,
    canSignOut: true,
    error: why,
  });

  // A check that failed without saying why still tells the owner what happened, and still lets them start over.
  const blind = updatesView(status({ access: "unknown", account: { login: "octo" } }), "owner");
  assert.equal(blind.state, "signed_in_unknown");
  assert.equal(blind.action, "check");
  assert.equal(blind.label, "Comprobar de nuevo");
  assert.equal(blind.canSignOut, true);
  assert.equal(blind.error, "No se pudo leer tu acceso en GitHub");
  assert.notEqual(blind.action, "sign_in", "an account is signed in: Get updates would start a new code");

  // A device key's client (the phone) only reads that state.
  const device = updatesView(unknown, "device");
  assert.equal(device.state, "signed_in_unknown");
  assert.equal(device.readOnly, true);
  assert.equal(device.action, null);
  assert.equal(device.label, "");
  assert.equal(device.link, null);
  assert.equal(device.canSignOut, false);
});

test("signed in without an account is still not the signed-out view: it offers Sign out, never a second code", () => {
  // B1: signed in but the account read failed (`/user` 5xx, offline, a revoked token answering 401). The status says
  // so with `signed_in`, and the daemon refuses a sign-in while signed in with 409 `already signed in`, so "Get
  // updates" here would be a dead end.
  const blind = status({ access: "unknown", signed_in: true });
  assert.deepEqual(updatesView(blind, "owner"), {
    state: "signed_in_unknown",
    readOnly: false,
    action: "check",
    label: "Comprobar de nuevo",
    link: null,
    canSignOut: true,
    error: UNKNOWN_ACCESS,
  });
  // The check's own reason wins over the fallback text.
  assert.equal(updatesView(status({ access: "unknown", signed_in: true, error: "GitHub answered 503 for the account" }), "owner").error, "GitHub answered 503 for the account");
  // Without the flag (an older daemon) only the account can tell: no account is the signed-out view.
  assert.equal(updatesView(status({ access: "unknown", account: null }), "owner").state, "signed_out");
  assert.equal(updatesView(status({ access: "unknown", signed_in: false, account: null }), "owner").state, "signed_out");
  // A device key's client reads the same state and never signs that PC out.
  const phone = updatesView(blind, "device");
  assert.equal(phone.state, "signed_in_unknown");
  assert.equal(phone.action, null);
  assert.equal(phone.label, "");
  assert.equal(phone.canSignOut, false);
});

test("the status's error reaches every view the section renders", () => {
  const why = "GitHub answered 500 for Hydro-APP/hydro";
  const withError = (over: Partial<UpdateStatus>) => updatesView(status({ error: why, ...over }), "owner");
  assert.equal(withError({ access: "unknown", account: { login: "octo" } }).error, why, "signed in, access unknown");
  assert.equal(withError({ access: "unknown", account: null }).error, why, "signed out");
  for (const access of ["none", "requested", "invited", "granted"] as const) assert.equal(withError({ access }).error, why, access);
  const signingIn = status({ access: "unknown", account: null, error: why, sign_in: { user_code: "ABCD-1234", verification_uri: "https://github.com/login/device", expires_at: "x" } });
  assert.equal(updatesView(signingIn, "owner").error, why, "signing in");
  assert.equal(updatesView(status(), "owner").error, null, "no error, nothing to tell");
  assert.equal(updatesView(null, "owner").error, null, "an older daemon");
});

test("while the device flow runs the section shows the code's page and offers nothing else", () => {
  const signIn = status({ access: "unknown", account: null, sign_in: { user_code: "ABCD-1234", verification_uri: "https://github.com/login/device", expires_at: "2025-01-01T00:05:00Z" } });
  const owner = updatesView(signIn, "owner");
  assert.equal(owner.state, "signing_in");
  assert.equal(owner.action, null);
  assert.deepEqual(owner.link, { label: "Abrir GitHub", url: "https://github.com/login/device" });
  assert.equal(updatesView(signIn, "device").state, "signed_out", "devices never get the code");
});

test("no access yet: Request access; requested: waiting, with the issue; invited: accept, then check again", () => {
  assert.deepEqual(updatesView(status({ access: "none" }), "owner"), { state: "none", readOnly: false, action: "request", label: "Pedir acceso", link: null, canSignOut: true, error: null });

  const requested = updatesView(status({ access: "requested", request_url: "https://github.com/Hydro-APP/access/issues/3" }), "owner");
  assert.equal(requested.state, "requested");
  assert.equal(requested.action, null);
  assert.deepEqual(requested.link, { label: "Ver la solicitud", url: "https://github.com/Hydro-APP/access/issues/3" });

  const invited = updatesView(status({ access: "invited", invitation_url: "https://github.com/Hydro-APP/hydro/invitations" }), "owner");
  assert.equal(invited.state, "invited");
  assert.equal(invited.action, "check");
  assert.equal(invited.label, "Comprobar de nuevo");
  assert.deepEqual(invited.link, { label: "Aceptar la invitación", url: "https://github.com/Hydro-APP/hydro/invitations" });

  assert.equal(updatesView(status({ access: "requested" }), "owner").link, null, "no link without the URL");
});

test("granted: Check now, or Install with the release notes when a newer release exists", () => {
  const granted = updatesView(status({ latest: { version: "0.1.2", published_at: "2025-01-01T00:00:00Z" } }), "owner");
  assert.equal(granted.state, "granted");
  assert.equal(granted.action, "check");
  assert.equal(granted.label, "Comprobar ahora");
  assert.equal(granted.link, null);

  const available = updatesView(
    status({ available: true, latest: { version: "0.1.3", published_at: "2025-01-01T00:00:00Z", notes_url: "https://github.com/Hydro-APP/hydro/releases/tag/v0.1.3" } }),
    "owner",
  );
  assert.equal(available.action, "install");
  assert.equal(available.label, "Instalar");
  assert.deepEqual(available.link, { label: "Notas de la versión", url: "https://github.com/Hydro-APP/hydro/releases/tag/v0.1.3" });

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
    assert.equal(view.canSignOut, false, `${access} must not offer Sign out to a device`);
    assert.equal(view.state, access === "none" ? "none" : access);
  }
});

test("Sign out is offered in every state where the owner is signed in, and never otherwise", () => {
  for (const access of ["none", "requested", "invited", "granted"] as const) {
    assert.equal(updatesView(status({ access, invitation_url: "https://github.com/Hydro-APP/hydro/invitations" }), "owner").canSignOut, true, access);
  }
  assert.equal(updatesView(status({ access: "unknown", account: null }), "owner").canSignOut, false, "signed out: nothing to sign out of");
  assert.equal(updatesView(status({ access: "unknown", account: { login: "octo" } }), "owner").canSignOut, true, "signed in, access unknown: the owner can still sign out");
  const signIn = status({ access: "unknown", account: null, sign_in: { user_code: "ABCD-1234", verification_uri: "https://github.com/login/device", expires_at: "x" } });
  assert.equal(updatesView(signIn, "owner").canSignOut, false, "a device flow that has not finished is not a signed-in account");
  assert.equal(updatesView(status({ access: "granted" }), "device").canSignOut, false, "the phone never signs the PC out");
  assert.equal(updatesView(null, "owner").canSignOut, false);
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

test("the install's progress words name each state, and its failure carries the daemon's error", () => {
  assert.equal(installWords("downloading"), "Descargando el instalador…");
  assert.equal(installWords("verifying"), "Comprobando el instalador…");
  assert.equal(installWords("launching"), "Iniciando el instalador…");
  assert.equal(installWords("failed"), "La instalación falló");
  assert.deepEqual(installText({ state: "downloading" }), { title: "Instalando", detail: "Descargando el instalador…", failed: false });
  assert.deepEqual(installText({ state: "verifying" }), { title: "Instalando", detail: "Comprobando el instalador…", failed: false });
  assert.deepEqual(installText({ state: "launching" }), { title: "Instalando", detail: "Iniciando el instalador…", failed: false });
  assert.deepEqual(installText({ state: "failed", error: "the checksum did not match" }), { title: "Instalación fallida", detail: "the checksum did not match", failed: true });
  assert.deepEqual(installText({ state: "failed" }), { title: "Instalación fallida", detail: "La instalación falló", failed: true }, "a failure without a reason still says something");
  assert.equal(installText(null), null, "nothing to say while no install runs");
  assert.equal(installText(undefined), null);
});

test("a refused install shows the daemon's own 409 words, not an HTTP prefix", () => {
  assert.equal(errorText(409, "Conflict", JSON.stringify({ error: "an update is already being installed" })), "an update is already being installed");
});

test("an external page opens by itself the way the section's links open: a new tab, no opener, no referrer", () => {
  const made: ExternalAnchor[] = [];
  let appended = 0;
  const doc: ExternalDoc = {
    createElement: (tag) => {
      assert.equal(tag, "a");
      const a = { href: "", target: "", rel: "", clicks: 0, click() { this.clicks++; }, removed: 0, remove() { this.removed++; } };
      made.push(a as unknown as ExternalAnchor);
      return a as unknown as ExternalAnchor;
    },
    body: { appendChild: () => void appended++ },
  };
  assert.equal(openExternal("https://github.com/login/device", doc), true);
  assert.equal(made.length, 1);
  assert.equal(made[0].href, "https://github.com/login/device");
  assert.equal(made[0].target, "_blank");
  assert.equal(made[0].rel, "noopener noreferrer");
  assert.equal(appended, 1, "the anchor is in the page when it is clicked");
  assert.equal((made[0] as unknown as { clicks: number }).clicks, 1);
  assert.equal((made[0] as unknown as { removed: number }).removed, 1, "and gone afterwards");
  assert.equal(openExternal("", doc), false, "an empty URL opens nothing");
  assert.equal(made.length, 1);
  const broken: ExternalDoc = { createElement: () => { throw new Error("no DOM"); }, body: { appendChild: () => {} } };
  assert.equal(openExternal("https://github.com/login/device", broken), false, "a refused open is no crash");
});

test("the section polls every 3 s while signing in or installing, and stops otherwise", () => {
  assert.equal(POLL_MS, 3000);
  assert.equal(shouldPoll(status({ access: "unknown", sign_in: { user_code: "ABCD-1234", verification_uri: "https://github.com/login/device", expires_at: "x" } })), true);
  for (const state of ["downloading", "verifying"] as const) assert.equal(shouldPoll(status({ install: { state } })), true, state);
  // Launching is the last thing the daemon does: the installer is running, so asking again only repeats it.
  assert.equal(shouldPoll(status({ install: { state: "launching" } })), false);
  assert.equal(shouldPoll(status({ install: { state: "failed", error: "the checksum did not match" } })), false);
  assert.equal(shouldPoll(status()), false);
  assert.equal(shouldPoll(null), false);
});

test("a sign-in the section started keeps asking until the account or the error arrives, and only until the code expires", () => {
  const until = 1_000_000;
  const signedOut = status({ access: "unknown", account: null });
  // The flow's answer is in, but the check that follows has not answered yet: the section must not stop here (S8).
  assert.equal(shouldPoll(signedOut, until, until - 1), true);
  assert.equal(shouldPoll(signedOut, until, until), false, "the code expired: stop asking");
  assert.equal(shouldPoll(signedOut, null, until - 1), false, "no sign-in was started here: nothing to wait for");
  assert.equal(shouldPoll(status({ access: "granted", account: { login: "octo" } }), until, until - 1), false, "the account arrived");
  assert.equal(
    shouldPoll(status({ access: "unknown", account: { login: "octo" }, error: "GitHub sent an unreadable list for Hydro-APP/access" }), until, until - 1),
    false,
    "the check answered, with a reason",
  );
  assert.equal(
    shouldPoll(status({ access: "unknown", account: null, error: "GitHub answered 500 for the account" }), until, until - 1),
    false,
    "the check failed: the user is told instead of waiting",
  );
  assert.equal(shouldPoll(status({ access: "granted", account: { login: "octo" }, install: { state: "downloading" } }), null, until - 1), true, "an install still polls");
});

test("the phone opens the GitHub release page, and never the APK asset itself (S12)", () => {
  const apk = "https://github.com/Hydro-APP/hydro/releases/download/v0.1.3/hydro-0.1.3.apk";
  const notes = "https://github.com/Hydro-APP/hydro/releases/tag/v0.1.3";
  assert.deepEqual(phoneDownload({ apk_url: apk, notes_url: notes }), { label: "Descargar desde GitHub", url: notes }, "the release page, not its asset");
  assert.deepEqual(phoneDownload({ notes_url: notes }), { label: "Descargar desde GitHub", url: notes });
  assert.equal(phoneDownload({ apk_url: apk, notes_url: "" }), null, "without a release page there is nothing to open");
  assert.equal(phoneDownload({ apk_url: apk }), null, "the asset alone is not the way in");
  assert.equal(phoneDownload({ notes_url: "" }), null, "an empty URL is no URL");
  assert.equal(phoneDownload({}), null);
  assert.equal(phoneDownload(null), null);
  assert.equal(phoneDownload(undefined), null);
});

test("the release page leaves the app through the external opener, whatever page it is opened from (S12)", () => {
  const notes = "https://github.com/Hydro-APP/hydro/releases/tag/v0.1.3";
  const link = phoneDownload({ notes_url: notes });
  assert.ok(link, "the release page is offered");
  // The Android app bundles the UI on tauri.localhost; a phone browser is served by a paired hydrod.
  assert.equal(externalUrl(link.url, "http://tauri.localhost/"), notes, "the app's own origin is left, so no in-app webview");
  assert.equal(externalUrl(link.url, "http://100.64.0.5:7420/"), notes, "and the paired machine's page too");
});

test("no phone update card downloads the APK inside Hydro: one button, the release page, no ask (S12)", () => {
  for (const file of ["UpdateNotice.svelte", "UpdatesSection.svelte"]) {
    const src = readFileSync(new URL(`../src/lib/${file}`, import.meta.url), "utf8");
    assert.doesNotMatch(src, /download=/, `${file} carries no download attribute`);
    assert.doesNotMatch(src, /href=\{?[^}"]*\.apk/, `${file} links no APK file`);
    assert.match(src, /tienes \{/, `${file} shows the version the phone has`);
    assert.match(src, /Notas de la versión/, `${file} links the release notes`);
    assert.match(src, /Se abre en la app de GitHub; si no está, en el navegador\./, `${file} says where the release page opens`);
  }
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
