// This daemon's preferences (`GET/PUT /api/preferences`) and their listeners, apart from api.ts: only the Settings sheet
// and the file panels (files, quick open) read or write them, so they arrive with those chunks and the first load holds
// neither. No value imports — the node tests import this file directly, so the caller passes api.ts's `api` in
// (references/ui-code.md).

/** This daemon's preferences (`GET/PUT /api/preferences`). */
export interface Preferences {
  /** Show the entries `.gitignore` hides in a space's files tree. */
  show_ignored: boolean;
}

/** api.ts's `api`, the one function these calls are made with. */
export type Api = <T>(token: string, method: string, path: string, body?: unknown) => Promise<T>;

/** Listeners of a saved preference: Settings and any Files panel, mounted or not. */
const preferenceListeners = new Set<(prefs: Preferences) => void>();

/** Calls `fn` with every saved preference until the returned function is called, so a panel that stays mounted under
 * the Settings sheet follows the switch instead of reading it once. */
export function onPreferences(fn: (prefs: Preferences) => void): () => void {
  preferenceListeners.add(fn);
  return () => {
    preferenceListeners.delete(fn);
  };
}

const preferenceOf = (p: Preferences): Preferences => ({ show_ignored: p?.show_ignored === true });

/** A daemon older than phase 17 answers 404, which api.ts's `HttpError` keeps on the error; anything else is real. */
const notFound = (e: unknown): boolean => (e as { status?: number } | null)?.status === 404;

/** This machine's preferences; an older daemon (404) hides the ignored files. */
export async function getPreferences(call: Api, token: string): Promise<Preferences> {
  try {
    return preferenceOf(await call<Preferences>(token, "GET", "/preferences"));
  } catch (e) {
    if (notFound(e)) return { show_ignored: false };
    throw e;
  }
}

/** Stores the preference on the machine `token` reaches and tells every listener; a rejected body reaches none. */
export async function setPreferences(call: Api, token: string, prefs: Preferences): Promise<Preferences> {
  const saved = preferenceOf(await call<Preferences>(token, "PUT", "/preferences", prefs));
  for (const fn of preferenceListeners) fn(saved);
  return saved;
}
