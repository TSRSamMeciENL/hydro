// A pairing link: `https://<name>.ts.net/?pair=HYD-XXXX-XXXX`. Opening it in a browser with no Hydro session pairs
// that browser by itself (see `pairFromLink` in pairing.ts), with its own device key and never the owner token. The
// code it carries is the same single-use 5-minute one the Android app types, so the link is read here, stripped from
// the address at once, and only then handed to the pairing module.

/** The `?pair=` value of a search string (`?pair=HYD-XXXX-XXXX`), as it came; null when there is none. */
export function linkCode(search: string): string | null {
  const raw = new URLSearchParams(search).get("pair")?.trim();
  return raw ? raw : null;
}

/** `href` without its pairing code, so it never stays in the address bar or the browser's history. */
export function withoutCode(href: string): string {
  try {
    const url = new URL(href);
    url.searchParams.delete("pair");
    return url.toString();
  } catch {
    return href;
  }
}

/** The link the dialog shows and encodes as its QR, from the HTTPS address Serve publishes and the open code. */
export function pairLink(https: string, code: string): string {
  return `${https.replace(/\/+$/, "")}/?pair=${code}`;
}
