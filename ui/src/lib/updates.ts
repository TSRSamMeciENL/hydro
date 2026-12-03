// In-app updates (odd/tasks/updates.md S3, S4, S6, S7): the PC's status as `GET /api/updates` sends it, and the rules the
// UI takes from it — which section state and action Settings offers, whether the start notice or the phone's app notice
// shows, how often to ask again, and the dismissed version. Pure: the components only wire it up.

/** `access` of S3: what `Hydro-APP/hydro` answers for the signed-in account, from its newest request in `Hydro-APP/access`. */
export type Access = "unknown" | "none" | "requested" | "invited" | "granted";

/** The GitHub device flow while it runs; the owner token's status only, devices never see the code. */
export interface UpdateSignIn {
  user_code: string;
  verification_uri: string;
  /** RFC 3339. */
  expires_at: string;
}

/** The newest release of `Hydro-APP/hydro`, present only with `access: "granted"`. */
export interface UpdateLatest {
  version: string;
  /** RFC 3339. */
  published_at?: string;
  notes_url?: string;
  /** The release asset's direct download URL for `hydro-<version>.apk`; absent when that release has no APK (S7, T4). */
  apk_url?: string;
}

export type InstallState = "downloading" | "verifying" | "launching" | "failed";

/** The installer download an install is running (S4); `error` says why it failed. */
export interface UpdateInstall {
  state: InstallState;
  error?: string;
}

/** `GET /api/updates` (S3): every field but `current`, `access` and `available` is omitted when unknown or absent. */
export interface UpdateStatus {
  /** hydrod's own version. */
  current: string;
  /** The signed-in GitHub account; null when signed out. */
  account?: { login: string } | null;
  /**
   * Whether this machine holds a GitHub token, even when the last check could not read the account (S8, B1): the
   * section keeps its signed-in view and its Sign out instead of offering a sign-in the daemon refuses with 409.
   * Absent when false, and from daemons older than this field.
   */
  signed_in?: boolean;
  access: Access;
  /** `access: "requested"`: the open issue in `Hydro-APP/access`. */
  request_url?: string;
  /** `access: "invited"`: where the invitation is accepted. */
  invitation_url?: string;
  sign_in?: UpdateSignIn;
  latest?: UpdateLatest;
  /** The newest release is newer than `current`. */
  available: boolean;
  install?: UpdateInstall;
  /** RFC 3339: when the last check ran. */
  checked_at?: string;
  /** Why the last check failed, in the daemon's words. */
  error?: string;
}

/** Who is looking: the PC's owner token, or a device key (the phone). */
export type Role = "owner" | "device";

/** What the Updates section shows; `unsupported` renders nothing (a hydrod older than the updates routes answers 404). */
export type UpdatesState = "unsupported" | "signed_out" | "signing_in" | "signed_in_unknown" | "none" | "requested" | "invited" | "granted";

/** The primary button of a state. */
export type UpdatesAction = "sign_in" | "request" | "check" | "install";

/** A page the state opens outside Hydro (the device flow, the request, the invitation, the release notes). */
export interface UpdatesLink {
  label: string;
  url: string;
}

export interface UpdatesView {
  state: UpdatesState;
  /** A device key's client (the phone) never signs in, requests access or installs: it only shows the PC's state. */
  readOnly: boolean;
  /** The one primary action, null when the state has none or the client is read-only. */
  action: UpdatesAction | null;
  /** The primary action's label; empty when there is no action. */
  label: string;
  link: UpdatesLink | null;
  /** Whether the section offers Sign out: the owner is signed in, whatever the access state (S6). */
  canSignOut: boolean;
  /** Why the last check failed, in the daemon's words; `signed_in_unknown` falls back to [`UNKNOWN_ACCESS`] (S8). */
  error: string | null;
}

const NONE: UpdatesView = { state: "unsupported", readOnly: false, action: null, label: "", link: null, canSignOut: false, error: null };

/** What the section says when signed in and the check could not tell the access (S8). */
export const UNKNOWN_ACCESS = "No se pudo leer tu acceso en GitHub";

/** x.y.z as numbers, so `0.1.10` is newer than `0.1.9`; a release tag's leading `v` is allowed and missing parts are zero. */
function parts(v: string): number[] {
  return v
    .trim()
    .replace(/^[vV]/, "")
    .split(".")
    .map((p) => {
      const n = Number.parseInt(p, 10);
      return Number.isFinite(n) ? n : 0;
    });
}

/** -1 when `a` is older, 0 when the same, 1 when newer (S3's release compare). */
export function compareVersions(a: string, b: string): number {
  const pa = parts(a);
  const pb = parts(b);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const x = pa[i] ?? 0;
    const y = pb[i] ?? 0;
    if (x !== y) return x < y ? -1 : 1;
  }
  return 0;
}

/** What Settings' Updates section renders for this status and role (S6, and S7's read-only phone state). */
export function updatesView(status: UpdateStatus | null, role: Role): UpdatesView {
  const readOnly = role === "device";
  if (!status) return { ...NONE, readOnly };
  const link = (label: string, url: string | undefined): UpdatesLink | null => (url ? { label, url } : null);
  // A device flow runs while the account is still signed out: it wins over everything else in the owner's section.
  // Signed in with an access the check could not read is a state of its own: the machine holds a token (`signed_in`)
  // and/or the account is there, so it is not the signed-out view and never offers Get updates, which the daemon
  // answers with 409 `already signed in` (S8, B1).
  const state: UpdatesState =
    status.sign_in && !readOnly
      ? "signing_in"
      : status.access === "unknown"
        ? status.account || status.signed_in
          ? "signed_in_unknown"
          : "signed_out"
        : status.access;
  // Sign out is a state of its own: an approved account, one waiting for the approval, one without access, one
  // still asking and one whose access could not be read all hold a token the owner may throw away (S6, S8).
  const canSignOut =
    !readOnly && (state === "none" || state === "requested" || state === "invited" || state === "granted" || state === "signed_in_unknown");
  // Every state that has one says why the last check failed; the unknown access also says what it could not do.
  const error = state === "signed_in_unknown" ? (status.error ?? UNKNOWN_ACCESS) : (status.error ?? null);
  switch (state) {
    case "signing_in":
      return { state, readOnly, action: null, label: "", link: link("Abrir GitHub", status.sign_in?.verification_uri), canSignOut, error };
    case "signed_out":
      return { state, readOnly, action: readOnly ? null : "sign_in", label: readOnly ? "" : "Obtener actualizaciones", link: null, canSignOut, error };
    case "signed_in_unknown":
      return {
        state,
        readOnly,
        action: readOnly ? null : "check",
        label: readOnly ? "" : "Comprobar de nuevo",
        link: null,
        canSignOut,
        error,
      };
    case "none":
      return { state, readOnly, action: readOnly ? null : "request", label: readOnly ? "" : "Pedir acceso", link: null, canSignOut, error };
    case "requested":
      return { state, readOnly, action: null, label: "", link: readOnly ? null : link("Ver la solicitud", status.request_url), canSignOut, error };
    case "invited":
      return {
        state,
        readOnly,
        action: readOnly ? null : "check",
        label: readOnly ? "" : "Comprobar de nuevo",
        link: readOnly ? null : link("Aceptar la invitación", status.invitation_url),
        canSignOut,
        error,
      };
    default:
      if (readOnly) return { state: "granted", readOnly, action: null, label: "", link: null, canSignOut, error };
      // An installable release takes the primary button; the notes page it links to stays reachable either way.
      return status.available && status.latest
        ? { state: "granted", readOnly, action: "install", label: "Instalar", link: link("Notas de la versión", status.latest.notes_url), canSignOut, error }
        : { state: "granted", readOnly, action: "check", label: "Comprobar ahora", link: null, canSignOut, error };
  }
}

/** How the installer's progress reads, state by state (S4). */
export function installWords(state: InstallState): string {
  return state === "downloading"
    ? "Descargando el instalador…"
    : state === "verifying"
      ? "Comprobando el instalador…"
      : state === "launching"
        ? "Iniciando el instalador…"
        : "La instalación falló";
}

/** What the section and the start notice say while an install runs, or once it failed: null while none does (S4, S6). */
export function installText(install: InstallState | UpdateInstall | null | undefined): { title: string; detail: string; failed: boolean } | null {
  if (!install) return null;
  const state = typeof install === "string" ? install : install.state;
  const error = typeof install === "string" ? undefined : install.error;
  const failed = state === "failed";
  return { title: failed ? "Instalación fallida" : "Instalando", detail: failed ? error || installWords(state) : installWords(state), failed };
}

/** The little of a document `openExternal` uses, so a test can hand it a fake. */
export interface ExternalAnchor {
  href: string;
  target: string;
  rel: string;
  click(): void;
  remove(): void;
}

export interface ExternalDoc {
  createElement(tag: "a"): ExternalAnchor;
  body: { appendChild(node: ExternalAnchor): void };
}

/**
 * Opens a page outside Hydro without a click, the way the section's own links open (`target="_blank"`,
 * `rel="noopener noreferrer"`): the device flow's page must reach GitHub as soon as the sign-in starts (S6). A refused
 * open is `false`, not a crash: the section still shows the same URL as a link.
 */
export function openExternal(url: string, doc: ExternalDoc = document as unknown as ExternalDoc): boolean {
  if (!url) return false;
  try {
    const a = doc.createElement("a");
    a.href = url;
    a.target = "_blank";
    a.rel = "noopener noreferrer";
    doc.body.appendChild(a);
    a.click();
    a.remove();
    return true;
  } catch {
    return false;
  }
}

/** Whether the start notice tells about a release that was not dismissed yet (S6: "Not now" hides it for that version). */
export function shouldNotify(status: UpdateStatus | null, dismissed: string | null): boolean {
  if (!status?.available || !status.latest) return false;
  return status.latest.version !== dismissed;
}

/** Whether the phone app itself is older than the release the PC sees (S7). */
export function phoneUpdate(status: UpdateStatus | null, appVersion: string | null): boolean {
  const latest = status?.latest?.version;
  if (!latest || !appVersion) return false;
  return compareVersions(latest, appVersion) > 0;
}

/**
 * What the phone opens to get the new app (hydro-floating S12): the release page on GitHub, so Android hands the link to
 * the GitHub app when the phone has it installed and to the default browser otherwise — never an APK downloaded inside
 * Hydro. The daemon's `apk_url` is accepted but never opened; a release without a page has nothing to offer.
 */
export function phoneDownload(latest: Pick<UpdateLatest, "apk_url" | "notes_url"> | null | undefined): UpdatesLink | null {
  const url = latest?.notes_url;
  return url ? { label: "Descargar desde GitHub", url } : null;
}

/** The localStorage key holding the version "Not now" dismissed. */
export const DISMISSED_KEY = "hydro.updateDismissed";

export function dismissedVersion(store: Pick<Storage, "getItem">): string | null {
  try {
    return store.getItem(DISMISSED_KEY);
  } catch {
    return null;
  }
}

/** "Not now": this version's notice stays hidden (a newer release tells again). */
export function dismissUpdate(store: Pick<Storage, "getItem" | "setItem">, version: string): void {
  try {
    store.setItem(DISMISSED_KEY, version);
  } catch {}
}

/** How often the section asks again while a device flow or an install is under way, and never otherwise (S6). */
export const POLL_MS = 3000;

/** `launching` is the daemon's last state (the installer runs from then on), so it ends the polling. */
const BUSY: InstallState[] = ["downloading", "verifying"];

/**
 * Whether another `GET /api/updates` is due in `POLL_MS`: a device code is being awaited, the installer is on its way,
 * or a sign-in the section started is not confirmed yet. The flow can leave the status while the check that follows
 * it runs, so the wait ends with the account or with the check's reason, and never later than the code's expiry
 * (`until`, ms since the epoch) (S8).
 */
export function shouldPoll(status: UpdateStatus | null, until: number | null = null, now: number = Date.now()): boolean {
  if (!status) return false;
  if (status.sign_in) return true;
  if (status.install && BUSY.includes(status.install.state)) return true;
  return until !== null && now < until && !status.account && !status.error;
}

/**
 * The app's own version (its `tauri.conf.json`), through Tauri's app module with the IPC it already injects: null in a
 * browser, and null when the app's capability does not grant that command, so the phone notice simply stays away.
 */
export async function appVersion(w: unknown): Promise<string | null> {
  const invoke = (w as { __TAURI_INTERNALS__?: { invoke?: (cmd: string, args?: Record<string, unknown>) => Promise<unknown> } } | null)?.__TAURI_INTERNALS__?.invoke;
  if (typeof invoke !== "function") return null;
  try {
    const v = await invoke("plugin:app|version");
    return typeof v === "string" && v ? v : null;
  } catch {
    return null;
  }
}
