/**
 * What a console terminal tells the daemon about its size. A console open on several devices has the size of the one
 * the user is on, so each size says whether this device is in use; sizes of hidden or collapsed terminals are never
 * sent (the daemon ignores them too).
 */

/** How long after the page is shown (the app opened, the window brought back) its terminal counts as in use. */
export const SHOWN_GRACE = 5000;

/**
 * Whether a measured size (FitAddon's proposal, undefined when it cannot measure) is one to fit and send: at least 10
 * columns by 3 rows. A minimized window or a hidden layer measures as a couple of cells.
 */
export const usable = (size: { cols: number; rows: number } | undefined): boolean => size?.cols! >= 10 && size!.rows >= 3;

/**
 * Whether the user is on this device: the page is visible and was just tapped, clicked or typed in (`activated`, the
 * browser's user activation) or shown less than SHOWN_GRACE ms ago. Undefined where the browser does not track
 * activation: the daemon then uses the client's first size, as before.
 */
export const inUse = (visible: boolean, activated: boolean | undefined, shownFor: number): boolean | undefined =>
  visible && (activated === undefined ? undefined : activated || shownFor < SHOWN_GRACE);
