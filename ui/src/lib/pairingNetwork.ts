// "Link a phone" reaches the phone through Tailscale (phase 11 S8): `GET /api/network` says whether it is installed,
// running and listened on; `POST /api/network/tailscale` turns it on. Daemons older than phase 11 answer 404.
// Since browser-phone T1 it also says whether `tailscale serve` publishes HTTPS, which is what lets a phone with no
// app store open Hydro in its browser and pair itself from a link.

export interface HttpsStatus {
  /** `tailscale serve` publishes this daemon over HTTPS. */
  on: boolean;
  /** Its `https://` address while `on`: the MagicDNS name, without a port. */
  url: string | null;
  /** Serve is not enabled for this tailnet yet: Tailscale's own link enables it. */
  link: string | null;
  /** Tailscale's own message when Serve could not be read or changed. */
  error: string | null;
}

export interface Network {
  tailscale: { installed: boolean; running: boolean; ip: string | null; dns_name: string | null; listening: boolean };
  port: number;
  /** Absent from a daemon that does not read `tailscale serve`. */
  https?: HttpsStatus;
}

/** checking: asking hydrod; unknown: an older daemon, the owner types the address; starting: turning Tailscale on. */
export type NetState =
  | { kind: "checking" }
  | { kind: "unknown" }
  | { kind: "not-installed" }
  | { kind: "starting" }
  | { kind: "needs-login"; url: string | null }
  | { kind: "ready"; url: string }
  | { kind: "error"; message: string };

/** What the dialog says about HTTPS: off (a button turns it on), on (a button turns it off), waiting for Serve to be
 *  enabled for the tailnet (Tailscale's link), Tailscale's failure, or an older daemon with no such control. */
export type HttpsState =
  | { kind: "unsupported" }
  | { kind: "off" }
  | { kind: "on"; url: string }
  | { kind: "serve-off"; link: string }
  | { kind: "error"; message: string };

export const TAILSCALE_DOWNLOAD = "https://tailscale.com/download/windows";

/** `http://<MagicDNS name or Tailscale IP>:<port>`, today's phone address; null without either. */
export function tailscaleUrl(n: Network): string | null {
  const host = n.tailscale.dns_name?.replace(/\.$/, "") || n.tailscale.ip;
  return host ? `http://${host.includes(":") ? `[${host}]` : host}:${n.port}` : null;
}

/** The `https://` address a browser opens when Serve publishes this daemon; null otherwise. */
export function httpsUrl(n: Network | null): string | null {
  const url = n?.https?.on ? n.https.url : null;
  return url && /^https:\/\/[^/]+$/.test(url) ? url.replace(/\/+$/, "") : null;
}

/** What `GET /api/network` says about HTTPS; an older daemon (no `https` field) has no control to offer. */
export function httpsState(n: Network | null): HttpsState {
  const https = n?.https;
  if (!https) return { kind: "unsupported" };
  if (https.error) return { kind: "error", message: https.error };
  if (https.link) return { kind: "serve-off", link: https.link };
  if (https.on && httpsUrl(n)) return { kind: "on", url: httpsUrl(n)! };
  // On, but Tailscale gives this machine no MagicDNS name: the certificate has no host to be issued for.
  if (https.on) return { kind: "error", message: "Tailscale publica HTTPS, pero no da un nombre MagicDNS para este equipo: actívalo en Tailscale para poder abrirlo desde el teléfono." };
  return { kind: "off" };
}

/** The link the dialog shows and encodes as its QR: the code pairs the browser that opens it, never the owner token. */
export function pairLink(https: string, code: string): string {
  return `${https.replace(/\/+$/, "")}/?pair=${code}`;
}

/** What `GET /api/network` means for the dialog; "starting" asks it to turn Tailscale on. HTTPS first: with it, the
 *  phone reaches this daemon through `tailscale serve` and hydrod need not listen on the tailnet address itself. */
export function fromNetwork(n: Network): NetState {
  if (!n.tailscale.installed) return { kind: "not-installed" };
  const secure = httpsUrl(n);
  if (secure) return { kind: "ready", url: secure };
  const url = tailscaleUrl(n);
  return n.tailscale.listening && url ? { kind: "ready", url } : { kind: "starting" };
}

/** The answer of `POST /api/network/tailscale`: a sign-in, the network when it says so, else null (check again). */
export function fromStart(body: unknown): NetState | null {
  const b = (body ?? {}) as Record<string, unknown>;
  if (b.needs_login === true || b.status === "needs_login" || b.state === "needs_login") {
    const url = [b.login_url, b.auth_url, b.url].find((u): u is string => typeof u === "string" && /^https?:\/\//i.test(u));
    return { kind: "needs-login", url: url ?? null };
  }
  if (b.tailscale && typeof b.port === "number") {
    const state = fromNetwork(b as unknown as Network);
    return state.kind === "starting" ? null : state;
  }
  return null;
}

/** The network checked again after turning Tailscale on: never a second start. */
export function afterStart(n: Network): NetState {
  const state = fromNetwork(n);
  return state.kind === "starting" ? { kind: "error", message: "Tailscale está activo, pero hydrod aún no escucha en él. Vuelve a comprobar en un momento." } : state;
}

/** A failed request: 404 is a daemon without `/api/network`; anything else is shown as hydrod said it. The daemon
 * answers in Spanish ("no encontrado"); the English wording stays for a daemon built before that. */
export function fromError(message: string): NetState {
  if (/^(not found|no encontrado)$/i.test(message.trim()) || /^HTTP 404\b/.test(message)) return { kind: "unknown" };
  return { kind: "error", message };
}

/** The Devices page's status line; null when hydrod does not say. */
export function networkLine(n: Network | null): string | null {
  if (!n) return null;
  const t = n.tailscale;
  if (!t.installed) return "Tailscale no está instalado: los teléfonos aún no pueden llegar a este ordenador";
  if (!t.running) return "Tailscale detenido: se enciende al vincular un teléfono";
  const secure = httpsUrl(n);
  if (secure) return `Accesible por HTTPS en ${secure}`;
  const url = tailscaleUrl(n);
  return t.listening && url ? `Accesible por Tailscale en ${url}` : "Tailscale activo, aún sin escuchar: se inicia al vincular un teléfono";
}
