// Restoring a project's saved consoles when it is opened (odd/tasks/restore-consoles.md S2, S3): the rules behind
// App.svelte's one `POST /api/spaces/{id}/consoles/restore`. No value imports: the node tests import this file directly
// (references/ui-code.md), so the caller passes the daemon's answer in.
import type { Console, Space } from "./api";

/** What this session already asked a space for its saved consoles: `"restoring"` while the call is out, `"asked"` once
 * it settled (restored, `[]`, an older daemon's 404/405 or a failed call: all of them are asked). */
export type RestoreTries = Record<string, "restoring" | "asked">;

/**
 * Whether opening `space` asks hydrod to bring back its saved consoles (S3): only a project with no console that this
 * session has not asked yet. A project with a live console is never asked, so its consoles are never doubled, and a
 * project is never asked again while the call is in flight nor after it answered.
 */
export function shouldRestore(space: Pick<Space, "id" | "consoles">, tries: RestoreTries): boolean {
  return space.consoles.length === 0 && tries[space.id] === undefined;
}

/** The memo while the call is out; the same record when the space was already asked, so callers can compare. */
export function markRestoring(tries: RestoreTries, spaceId: string): RestoreTries {
  return tries[spaceId] ? tries : { ...tries, [spaceId]: "restoring" };
}

/** The memo once the call settled, whatever it answered: `[]`, the restored consoles, an older daemon's 404/405 and a
 * failed call all leave the project asked, so the same project is never asked twice in a session. */
export function markAsked(tries: RestoreTries, spaceId: string): RestoreTries {
  return tries[spaceId] === "asked" ? tries : { ...tries, [spaceId]: "asked" };
}

/** The consoles a restore answer brings back: the daemon's own list in its order (`Console[]`), and `[]` for anything
 * else — an older paired daemon answers 404/405 for the route it does not have, and a failure answers nothing. */
export function restoredConsoles(answer: unknown): Console[] {
  if (!Array.isArray(answer)) return [];
  return answer.filter((c): c is Console => !!c && typeof c === "object" && typeof (c as Console).id === "string" && (c as Console).id !== "");
}

/** The console the opened project shows once its consoles are back: the first one restored, in the daemon's order. */
export function firstRestored(consoles: readonly Console[]): string | null {
  return consoles[0]?.id ?? null;
}
