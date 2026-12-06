// The clipboard of a console on a PC (odd/tasks/remote-clipboard.md S1a, S1b, S2a). xterm 6 turns Ctrl+V into ^V and
// cancels the key, so the browser never pastes, and sends ^C even over a selection: the console takes these keys first.

type Key = { type: string; key: string; ctrlKey: boolean; shiftKey: boolean; altKey: boolean; metaKey: boolean };

/**
 * What a key does to the clipboard: "paste" (Ctrl+V, Ctrl+Shift+V, Shift+Insert) lets the browser raise its paste
 * event, "copy" (Ctrl+Shift+C, or Ctrl+C over a selection) copies it; null leaves the key to the terminal, so Ctrl+C
 * without a selection still interrupts the program.
 */
export function clipboardKey(e: Key, hasSelection: boolean): "copy" | "paste" | null {
  if (e.type !== "keydown" || e.altKey || e.metaKey) return null;
  const k = e.key.toLowerCase();
  if (e.ctrlKey && k === "v") return "paste";
  if (!e.ctrlKey && e.shiftKey && e.key === "Insert") return "paste";
  if (e.ctrlKey && k === "c" && (e.shiftKey || hasSelection)) return "copy";
  return null;
}

/**
 * Copies the terminal's selection. The desktop app's WebView2 rejects `navigator.clipboard.writeText`, so the page's own
 * copy command goes first: its copy event reaches xterm, which puts the selection on the clipboard without any
 * permission. The async clipboard only covers a refused or missing command.
 */
export function copySelection(
  text: string,
  doc: { execCommand(command: string): boolean },
  clipboard?: { writeText(text: string): Promise<void> },
) {
  if (text && !doc.execCommand("copy")) clipboard?.writeText(text).catch(() => {});
}
