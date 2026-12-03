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
 * A fit a console terminal asks for: `fit` measures its host and tells the daemon the grid it then shows, `force` does
 * the same even when the grid did not change (attaching, the page coming back to this device).
 */
export type Fit = "none" | "fit" | "force";

/**
 * Two fits asked for before the frame that runs them are one: a forced one keeps its force, and a plain fit never
 * downgrades it.
 */
export const mergeFit = (asked: Fit, again: Fit): Fit =>
  asked === "force" || again === "force" ? "force" : asked === "fit" || again === "fit" ? "fit" : "none";

/** The fits one terminal asks for. */
export interface Fits {
  /** Asks for a fit: it runs in the next animation frame, joined with every ask made before that frame. */
  ask(fit: Fit): void;
  /** Forgets a fit whose frame has not run yet (the terminal was disposed). */
  cancel(): void;
}

/**
 * Gathers a terminal's fits into the animation frame that runs them. A fit measured in the same task as the mount, the
 * socket opening or the renderer loading measures a host the layout has not settled yet (and, on the first frame, a cell
 * xterm's renderer has not measured), so each of those fits would fit and send its own grid (phase 21, S3). One frame
 * comes after the layout, and the asks that reach it are one fit carrying the strongest ask.
 */
export const fits = (request: (run: () => void) => number, stop: (id: number) => void, run: (fit: Fit) => void): Fits => {
  let pending: Fit = "none";
  let frame: number | undefined;
  const flush = () => {
    frame = undefined;
    const fit = pending;
    pending = "none";
    if (fit !== "none") run(fit);
  };
  return {
    ask(fit: Fit) {
      pending = mergeFit(pending, fit);
      if (pending === "none" || frame !== undefined) return;
      frame = request(flush);
    },
    cancel() {
      if (frame !== undefined) stop(frame);
      frame = undefined;
      pending = "none";
    },
  };
};
