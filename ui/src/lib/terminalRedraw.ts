// The console program's forced redraw, loaded on the first redraw (the replay ending, the Redraw button) so it stays out
// of the first-load bundle. It imports nothing but types: the usable-size rule comes from the caller (`usable` in
// terminalSize.ts), so the test runner loads this module without a bundler.
import type { Grid } from "./terminalSize";

/** Whether a grid is one to fit and send (terminalSize.ts `usable`), asked by the caller so this module stays pure. */
type Usable = (grid: Grid | undefined) => boolean;

/**
 * The two resize frames that force the console's program to repaint its screen, or none when there is no usable grid.
 *
 * A TUI (Claude, Codex, Pi) draws by moving the cursor, and the daemon trims those modes from the scrollback it replays
 * when a client attaches: a freshly attached terminal can stay blank or half-drawn until new output arrives. A resize
 * makes the shell re-lay out and the TUI redraw every row, so the repaint changes the grid and gives it back. It shrinks
 * one column, borrows a row when the width is already the smallest usable, and grows one column when both are.
 */
export const nudge = (grid: Grid | undefined, ok: Usable): Grid[] => {
  if (!ok(grid)) return [];
  const at = { cols: grid!.cols, rows: grid!.rows };
  const narrower = { cols: at.cols - 1, rows: at.rows };
  if (ok(narrower)) return [narrower, at];
  const shorter = { cols: at.cols, rows: at.rows - 1 };
  if (ok(shorter)) return [shorter, at];
  return [{ cols: at.cols + 1, rows: at.rows }, at];
};

/** The parts of an xterm terminal a redraw touches (kept structural so this module never imports xterm). */
interface Screen {
  cols: number;
  rows: number;
  refresh(start: number, end: number): void;
  clearTextureAtlas(): void;
}

/**
 * Redraws what is already in the buffer: the WebGL renderer's glyph atlas is built at whatever cell it had when it
 * loaded, and glyphs stay blurry (and stale spans of rows stay blank) until it is rebuilt at the cell the font and the
 * fit settle on.
 */
export const repaint = (term: Screen): void => {
  if (term.rows < 1) return;
  term.clearTextureAtlas();
  term.refresh(0, term.rows - 1);
};

/**
 * Repaints the buffer, then makes the console's program redraw its screen by changing the grid and giving it back: a
 * TUI repaints every row on a resize, which is the only way a just-attached terminal gets back the drawing the replay
 * dropped. Sends `nudge`'s frames and returns the grid the console ends on (the next fit compares against it), or
 * undefined when the grid is not usable and nothing was sent.
 */
export const redraw = (
  term: Screen,
  ok: Usable,
  send: (frame: { type: "resize"; cols: number; rows: number; in_use: boolean | undefined }) => void,
  in_use: boolean | undefined,
): Grid | undefined => {
  repaint(term);
  const frames = nudge({ cols: term.cols, rows: term.rows }, ok);
  for (const f of frames) send({ type: "resize", cols: f.cols, rows: f.rows, in_use });
  return frames[frames.length - 1];
};
