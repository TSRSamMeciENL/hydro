/**
 * What a console terminal tells the daemon about its size. A console open on several devices has the size of the one
 * the user is on, so each size says whether this device is in use; sizes of hidden or collapsed terminals are never
 * sent (the daemon ignores them too).
 */

/** How long after the page is shown (the app opened, the window brought back) its terminal counts as in use. */
export const SHOWN_GRACE = 5000;

/** The smallest grid a terminal shows and a console accepts: narrower or shorter is a hidden layer or a minimized
 *  window, not a screen. */
export const MIN_COLS = 10;
export const MIN_ROWS = 3;

/**
 * Whether a measured size (FitAddon's proposal, undefined when it cannot measure) is one to fit and send: at least 10
 * columns by 3 rows. A minimized window or a hidden layer measures as a couple of cells.
 */
export const usable = (size: { cols: number; rows: number } | undefined): boolean =>
  size?.cols! >= MIN_COLS && size!.rows >= MIN_ROWS;

/**
 * Whether the user is on this device: the page is visible and was just tapped, clicked or typed in (`activated`, the
 * browser's user activation) or shown less than SHOWN_GRACE ms ago. Undefined where the browser does not track
 * activation: the daemon then uses the client's first size, as before.
 */
export const inUse = (visible: boolean, activated: boolean | undefined, shownFor: number): boolean | undefined =>
  visible && (activated === undefined ? undefined : activated || shownFor < SHOWN_GRACE);

/** A grid the terminal can show and tell the daemon about. */
export interface Grid {
  cols: number;
  rows: number;
}

/**
 * The size to tell the daemon after a fit, or null when this fit must not be sent.
 *
 * A grid too small to use is never sent (a hidden layer, a minimized window), not even a forced one: the console keeps
 * the size it had. An unchanged grid is not sent twice, so a mount, the socket opening and the resize observer that
 * agree send one frame. `force` sends the grid anyway: attaching or the window coming back asserts this device's size
 * again, since the daemon may have applied another device's size meanwhile.
 *
 * A grid measured again after the renderer or the font finished measuring its cell is a different grid for the same
 * host, and it is sent: the earlier one was fitted with a cell that was too wide, so it did not fill the host and the
 * shell wrapped early (phase 17, S6).
 */
export const sizeToSend = (measured: Grid | undefined, last: Grid | undefined, force = false): Grid | null => {
  if (!usable(measured)) return null;
  const grid = { cols: measured!.cols, rows: measured!.rows };
  if (force || !last) return grid;
  return grid.cols === last.cols && grid.rows === last.rows ? null : grid;
};

/**
 * The two resize frames that force the console's program to repaint its screen, or none when there is no usable grid.
 *
 * A TUI (Claude, Codex, Pi) draws by moving the cursor, and the daemon trims those modes from the scrollback it replays
 * when a client attaches: a freshly attached terminal can stay blank or half-drawn until new output arrives. A resize
 * makes the shell re-lay out and the TUI redraw every row, so the repaint changes the grid and gives it back. It shrinks
 * one column, borrows a row when the width is already the smallest usable, and grows one column when both are.
 */
export const nudge = (grid: Grid | undefined): Grid[] => {
  if (!usable(grid)) return [];
  const at = { cols: grid!.cols, rows: grid!.rows };
  const narrower = { cols: at.cols - 1, rows: at.rows };
  if (usable(narrower)) return [narrower, at];
  const shorter = { cols: at.cols, rows: at.rows - 1 };
  if (usable(shorter)) return [shorter, at];
  return [{ cols: at.cols + 1, rows: at.rows }, at];
};
