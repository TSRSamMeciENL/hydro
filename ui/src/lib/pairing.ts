// Linking a phone to a machine (design/hydro-material/03-mobile.html, 05-desktop-devices.html): the QR text the
// desktop shows, the code the phone types, and the phone's `POST /api/pair` call to that machine.
import type { PairedEntry } from "./machines";

const CODE = /^HYD([A-Z0-9]{4})([A-Z0-9]{4})$/;
/** The daemon's limit for a device's name and platform. */
const MAX = 64;
/** An address that answers but has no Hydro behind it (a plain server, a router page, an empty 404). */
const NO_HYDRO = "En esa dirección no hay ningún Hydro. Comprueba la dirección del otro equipo y que tenga Hydro abierto.";

/** `http(s)://host[:port]` of a typed address; a missing scheme means http. Anything else is null. */
export function normalizeUrl(input: string): string | null {
  let s = input.trim();
  if (!s) return null;
  if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(s)) s = `http://${s}`;
  try {
    const u = new URL(s);
    return (u.protocol === "http:" || u.protocol === "https:") && u.hostname ? u.origin : null;
  } catch {
    return null;
  }
}

/** `HYD-XXXX-XXXX` from what was typed, in any case, with or without dashes; else null. */
export function normalizeCode(input: string): string | null {
  const m = CODE.exec(input.toUpperCase().replace(/[\s-]/g, ""));
  return m ? `HYD-${m[1]}-${m[2]}` : null;
}

/** The text the desktop encodes as a QR, in the daemon's own format. */
export function pairPayload(url: string, code: string): string {
  return `hydro://pair?url=${url}&code=${code}`;
}

/** Reads `hydro://pair?url=<url>&code=<code>`; null when it is not a usable pairing code. */
export function parsePairing(text: string): { url: string; code: string } | null {
  const s = text.trim();
  if (!/^hydro:\/\/pair\?/i.test(s)) return null;
  const q = new URLSearchParams(s.slice(s.indexOf("?") + 1));
  const url = normalizeUrl(q.get("url") ?? "");
  const code = normalizeCode(q.get("code") ?? "");
  return url && code ? { url, code } : null;
}

/** Whether the browser is already on the machine it would pair with (the page that serves the UI, a pairing link, the
 *  installed app): then its address needs no typing, only the code. The port is part of the machine; the scheme is not,
 *  because `tailscale serve` puts https in front of the same daemon (browser-phone L15 bug 1). */
export function sameMachine(url: string, origin: string): boolean {
  const machine = normalizeUrl(url);
  if (!machine) return false;
  try {
    return new URL(machine).host === new URL(origin).host;
  } catch {
    return false;
  }
}

/** Whether a phone could not reach this address: it points back at the computer itself. */
export function isLoopback(url: string): boolean {
  try {
    const host = new URL(url).hostname;
    return host === "localhost" || host === "[::1]" || /^127\./.test(host);
  } catch {
    return false;
  }
}

/** The daemon's address with the host the owner typed; its port stays unless the owner gave one. */
export function withAddress(base: string, address: string): string | null {
  const typed = address.trim();
  if (!typed) return null;
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(typed)) return normalizeUrl(typed);
  const url = normalizeUrl(typed);
  if (!url) return null;
  const u = new URL(url);
  if (!u.port) {
    try {
      u.port = new URL(base).port;
    } catch {}
  }
  return u.origin;
}

/** What the daemon's errors mean to the person linking; unknown errors are shown as they come. The daemon answers in
 * Spanish; the English keys stay for a daemon built before its messages were translated. */
export function pairError(message: string): string {
  switch (message) {
    case "invalid or expired code":
    case "código inválido o caducado":
      return "Código inválido o caducado. Un código sirve una vez y caduca a los 5 minutos: crea uno nuevo en el ordenador.";
    case "name too long":
    case "nombre demasiado largo":
      return `Nombre demasiado largo: ${MAX} caracteres como máximo.`;
    case "platform too long":
    case "plataforma demasiado larga":
      return `Plataforma demasiado larga: ${MAX} caracteres como máximo.`;
    case "too many attempts, try again later":
    case "demasiados intentos, inténtalo más tarde":
      return "Demasiados intentos; vuelve a probar más tarde (en 5 minutos).";
    case "Not Found":
    case "Bad Gateway":
    case "service unavailable":
    case "404":
    case "no encontrado":
      return NO_HYDRO;
    case "owner only":
    case "solo el propietario":
      return "Solo el propietario del ordenador puede hacer esto.";
    default:
      return message;
  }
}

/** Trades a code for this phone's own key on the machine at `url` (cross-origin, no cookies). */
export async function pairWith(fetcher: typeof fetch, url: string, code: string, name: string, platform: string): Promise<PairedEntry> {
  let res: Response;
  try {
    res = await fetcher(`${url}/api/pair`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ code, name, platform }),
      credentials: "omit",
    });
  } catch {
    throw new Error(`No se puede llegar a ${url}. Revisa la dirección y que este equipo esté en la misma red o tailnet.`);
  }
  const body = (await res.json().catch(() => null)) as Record<string, unknown> | null;
  const error = body && typeof body.error === "string" ? body.error : "";
  if (!res.ok) throw new Error(pairError(error || res.statusText));
  const paired = body && typeof body.device_id === "string" && typeof body.key === "string" ? body : null;
  // A page that answers 200 with no pairing answer is some other server, not Hydro: keeping its body as a key would
  // leave a machine that never answers.
  if (!paired) throw new Error(NO_HYDRO);
  const machine = paired.machine as { name?: string } | undefined;
  return { url, device_id: paired.device_id as string, key: paired.key as string, name: machine?.name || new URL(url).hostname };
}

/** "Chrome on Android" and "Android 14 · browser", from the browser's user agent. */
export function deviceLabel(ua: string): { name: string; platform: string } {
  let device = "";
  let os = "";
  let m: RegExpExecArray | null;
  if ((m = /Android ([\d.]+)/.exec(ua))) [device, os] = ["Android", `Android ${m[1]}`];
  else if ((m = /iPhone OS (\d+)_(\d+)/.exec(ua))) [device, os] = ["iPhone", `iOS ${m[1]}.${m[2]}`];
  else if (/iPad/.test(ua)) [device, os] = ["iPad", "iPadOS"];
  else if (/Windows/.test(ua)) [device, os] = ["Windows", "Windows"];
  else if (/Mac OS X/.test(ua)) [device, os] = ["Mac", "macOS"];
  else if (/CrOS/.test(ua)) [device, os] = ["Chromebook", "ChromeOS"];
  else if (/Linux/.test(ua)) [device, os] = ["Linux", "Linux"];
  const browser = /Edg(A|iOS)?\//.test(ua) ? "Edge" : /Firefox|FxiOS/.test(ua) ? "Firefox" : /CriOS|Chrome\//.test(ua) ? "Chrome" : /Safari\//.test(ua) ? "Safari" : "";
  const name = browser && device ? `${browser} en ${device}` : browser || device || "Navegador";
  return { name: name.slice(0, MAX), platform: (os ? `${os} · navegador` : "navegador").slice(0, MAX) };
}

/** A desktop linking to another PC (hydro-floating S7): "Hydro PC" on a desktop platform, so the other machine
 *  draws a monitor and never takes it for a phone (the daemon reads a phone by that platform). */
export function pcLabel(ua: string): { name: string; platform: string } {
  const os = /Android|iPhone|iPad/.test(ua)
    ? "PC"
    : /Windows/.test(ua)
      ? "Windows"
      : /Mac OS X/.test(ua)
        ? "macOS"
        : /CrOS/.test(ua)
          ? "ChromeOS"
          : /Linux/.test(ua)
            ? "Linux"
            : "PC";
  return { name: "Hydro PC", platform: `${os} · Hydro PC`.slice(0, MAX) };
}

/** The Android app links as "Hydro app" on "Android 14 · app". */
export function appLabel(ua: string): { name: string; platform: string } {
  const v = /Android ([\d.]+)/.exec(ua)?.[1];
  return { name: "App de Hydro", platform: `Android${v ? ` ${v}` : ""} · app` };
}

/** A pairing link that carries no Hydro code at all. */
export const LINK_INVALID =
  "Este enlace no lleva un código de vinculación válido. En el ordenador, abre Ajustes › Equipos y dispositivos, pulsa “Vincular un teléfono o PC” y usa el enlace nuevo.";

/** Pairs this browser with the daemon that served the page (`origin`) from the code a pairing link carries, and
 *  answers the device key it keeps as its session. Throws with [`linkError`]-ready text when the code no longer works. */
export async function pairFromLink(code: string, origin: string, ua: string, fetcher: typeof fetch = (input, init) => fetch(input, init)): Promise<string> {
  const label = deviceLabel(ua);
  try {
    const entry = await pairWith(fetcher, origin, code, label.name, label.platform);
    return entry.key;
  } catch (e) {
    throw new Error(linkError((e as Error).message));
  }
}

/** Why a link paired nothing, and how to get a new one: a code serves once and expires in five minutes. */
export function linkError(message: string): string {
  if (/caduc|inv[aá]lid|invalid or expired/i.test(message)) {
    return "Este enlace ya no sirve: cada código se usa una vez y caduca a los 5 minutos. En el ordenador, abre Ajustes › Equipos y dispositivos, pulsa “Vincular un teléfono o PC” y usa el enlace nuevo.";
  }
  return pairError(message);
}

/** "4:32" until the code expires, then null. */
export function countdown(expiresAt: string, now: number): string | null {
  const left = Math.ceil((Date.parse(expiresAt) - now) / 1000);
  if (!(left > 0)) return null;
  return `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`;
}
