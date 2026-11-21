/**
 * Typing straight into a terminal from a phone keyboard.
 *
 * Phone keyboards compose and autocorrect words inside a text field, then rewrite them; feeding those events to a
 * terminal duplicates text. Instead, an invisible field receives the keyboard and every change to its value is turned
 * into terminal input: backspaces for what disappeared, then what is new. The field always starts with a sentinel
 * character, so Backspace on an empty line still changes the value and reaches the terminal.
 */

export const SENTINEL = " ";
const DEL = "\x7f";
/** Longer field contents are dropped back to the sentinel (between words) to keep diffs small. */
const MAX_CHARS = 64;

export interface Step {
  /** What to send to the terminal. */
  send: string;
  /** What the field should contain afterwards. */
  value: string;
}

/** Translates a change of the field from `prev` to `next`. While `composing`, the field is left alone. */
export function applyEdit(prev: string, next: string, composing: boolean): Step {
  // Code points, so an emoji or accented letter is one character to delete, as the terminal sees it.
  const a = Array.from(prev);
  const b = Array.from(next);
  let common = 0;
  while (common < a.length && common < b.length && a[common] === b[common]) common++;
  const send = DEL.repeat(a.length - common) + b.slice(common).join("").replace(/\r?\n/g, "\r");
  if (composing) return { send, value: next };
  const reset = !next.startsWith(SENTINEL) || next.includes("\n") || b.length > MAX_CHARS;
  return { send, value: reset ? SENTINEL : next };
}

export interface KeyLike {
  key: string;
  ctrlKey: boolean;
  altKey: boolean;
  metaKey: boolean;
  isComposing: boolean;
}

const NAMED: Record<string, string> = {
  Enter: "\r",
  Tab: "\t",
  Escape: "\x1b",
  ArrowUp: "\x1b[A",
  ArrowDown: "\x1b[B",
  ArrowRight: "\x1b[C",
  ArrowLeft: "\x1b[D",
  Home: "\x1b[H",
  End: "\x1b[F",
  Delete: "\x1b[3~",
  PageUp: "\x1b[5~",
  PageDown: "\x1b[6~",
};

/**
 * Keys a hardware keyboard sends that are not text: arrows, Enter, Tab, Ctrl+letter, Alt+key. Returns null for keys
 * the field should handle itself (text, Backspace, keys of an ongoing composition).
 */
export function keyToSequence(e: KeyLike): string | null {
  if (e.isComposing || e.metaKey) return null;
  if (e.ctrlKey && e.key.length === 1 && /[a-z]/i.test(e.key)) {
    return String.fromCharCode(e.key.toUpperCase().charCodeAt(0) - 64);
  }
  if (e.key in NAMED) return NAMED[e.key];
  if (e.altKey && e.key.length === 1) return "\x1b" + e.key;
  return null;
}
