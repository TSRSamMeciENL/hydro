/** Above this size, highlighting would freeze phones; the viewer shows plain text instead. */
export const HIGHLIGHT_LIMIT = 400 * 1024;

export function escapeHtml(s: string): string {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}
