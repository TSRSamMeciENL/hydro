// Console names and order (spec odd/tasks/console-tabs.md S5, S6): the pure rules behind the desktop strip's drag and
// inline rename, the phone's long-press menu, and the labels every list shows. No value imports: the node tests import
// this file directly (references/ui-code.md), so callers pass what they need in.
import type { Console } from "./api";

/** A console's label everywhere one appears: the user's name when it has one, else the automatic title. A blank name
 * is no name (the daemon trims it, the UI never shows whitespace). */
export function consoleLabel(c: Pick<Console, "title" | "name">): string {
  return c.name?.trim() || c.title;
}

/** The longest name hydrod keeps (`PATCH /api/consoles/{id}`), in characters, not bytes. */
export const NAME_MAX = 64;

/** What the name field sends: `null` clears it back to the automatic title, as the daemon's `{"name": null}` does. */
export type NameCheck = { ok: true; name: string | null } | { ok: false; error: string };

/** Checks a typed name the way the daemon does before it is sent: trimmed, empty clears, at most `NAME_MAX`
 * characters, no control characters (they would break a tab label, a push notification or a terminal title). */
export function checkName(text: string): NameCheck {
  const name = text.trim();
  if (!name) return { ok: true, name: null };
  if ([...name].length > NAME_MAX) return { ok: false, error: `Un nombre puede tener como máximo ${NAME_MAX} caracteres.` };
  if (/\p{Cc}/u.test(name)) return { ok: false, error: "Un nombre no puede tener caracteres de control." };
  return { ok: true, name };
}

/** `ids` with `id` at `toIndex` (clamped to the ends); the same array when nothing moves, so callers can compare. */
export function moveConsole(ids: string[], id: string, toIndex: number): string[] {
  const from = ids.indexOf(id);
  if (from < 0) return ids;
  const to = Math.max(0, Math.min(ids.length - 1, toIndex));
  if (to === from) return ids;
  const out = [...ids];
  out.splice(from, 1);
  out.splice(to, 0, id);
  return out;
}

/** One step left (`-1`) or right (`+1`); the ends stay where they are. */
export function moveBy(ids: string[], id: string, delta: number): string[] {
  const from = ids.indexOf(id);
  return from < 0 ? ids : moveConsole(ids, id, from + delta);
}

/** Whether the phone's "Move left" / "Move right" can do anything: false at the ends and for one console. */
export function moveBounds(ids: readonly string[], id: string): { left: boolean; right: boolean } {
  const i = ids.indexOf(id);
  return { left: i > 0, right: i >= 0 && i < ids.length - 1 };
}

/** The slot a pointer at `x` names over the consoles' middles (`centers`, in strip order): 0 before the first tab,
 * `centers.length` past the last. Every tab it went by counts, so the drop lands where it was drawn. */
export function dropIndex(centers: readonly number[], x: number): number {
  let i = 0;
  while (i < centers.length && x >= centers[i]) i++;
  return i;
}

/** The order after dropping `id` in the slot `dropIndex` named: the dragged tab is out of the row by then, so a slot
 * to its right counts one place less. */
export function dropConsole(ids: string[], id: string, slot: number): string[] {
  const from = ids.indexOf(id);
  if (from < 0) return ids;
  const s = Math.max(0, Math.min(ids.length, slot));
  return moveConsole(ids, id, s > from ? s - 1 : s);
}

/** The consoles in `order` (the ids the strip sends), the ones it leaves out after them in their old order; the same
 * array when that order already holds, so an optimistic `$derived` does not see a change. */
export function orderConsoles(consoles: Console[], order: readonly string[]): Console[] {
  const by = new Map(consoles.map((c) => [c.id, c]));
  const out = order.flatMap((id) => by.get(id) ?? []);
  const seen = new Set(out.map((c) => c.id));
  out.push(...consoles.filter((c) => !seen.has(c.id)));
  return out.length === consoles.length && out.every((c, i) => c === consoles[i]) ? consoles : out;
}
