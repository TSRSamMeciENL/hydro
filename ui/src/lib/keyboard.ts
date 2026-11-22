// The phone keyboard (design/hydro-material/03-mobile.html): the shell is as tall as what the keyboard leaves
// visible, and the console's keyboard field follows the keyboard when Android hides it (back, the hide key), so the
// key bar's keyboard button stays a toggle. Loaded on touch devices only.

export interface Size {
  width: number;
  height: number;
}

/** What `window.visualViewport` reports. */
export interface Visual {
  height: number;
  scale: number;
}

/** The viewport's full height (no keyboard) at its width, and whether a keyboard was up while the field had focus. */
export interface Tracker {
  width: number;
  full: number;
  seen: boolean;
}

/** Shrinking less than this is browser bars or rounding, not a keyboard. */
const MIN_KEYBOARD = 120;

/** The shell's height: the visible part when a keyboard covers a page it did not resize; a pinch zoom is no keyboard. */
export function shellHeight(layout: number, visual: Visual | null): number {
  return visual && Math.abs(visual.scale - 1) < 0.01 ? Math.floor(Math.min(layout, visual.height)) : layout;
}

export function tracker(size: Size): Tracker {
  return { width: size.width, full: size.height, seen: false };
}

/**
 * One viewport change: whether a keyboard is up, and whether the focused field must blur because the keyboard it
 * had went away. Where the keyboard resizes nothing (no keyboard seen), nothing is blurred; a rotation starts over.
 */
export function keyboardStep(t: Tracker, size: Size, focused: boolean): { tracker: Tracker; up: boolean; blur: boolean } {
  if (size.width !== t.width) return { tracker: tracker(size), up: false, blur: false };
  const full = Math.max(t.full, size.height);
  const up = full - size.height >= MIN_KEYBOARD;
  return { tracker: { width: size.width, full, seen: focused && up }, up, blur: focused && t.seen && !up };
}

const size = (w: Window): Size => ({ width: w.innerWidth, height: w.visualViewport?.height ?? w.innerHeight });

/** Keeps `--vh` on `root` at the visible height and the page itself unscrolled (focus scrolls it into view). */
export function followViewport(w: Window, root: HTMLElement): () => void {
  const update = () => {
    root.style.setProperty("--vh", `${shellHeight(w.innerHeight, w.visualViewport)}px`);
    if (w.scrollX || w.scrollY) w.scrollTo(0, 0);
  };
  update();
  return watch(w, update);
}

/** Calls `blur` when Android hides the keyboard the focused field had. */
export function watchKeyboard(w: Window, focused: () => boolean, blur: () => void): () => void {
  let t = tracker(size(w));
  return watch(w, () => {
    const step = keyboardStep(t, size(w), focused());
    t = step.tracker;
    if (step.blur) blur();
  });
}

function watch(w: Window, fn: () => void): () => void {
  const v = w.visualViewport;
  w.addEventListener("resize", fn);
  v?.addEventListener("resize", fn);
  v?.addEventListener("scroll", fn);
  return () => {
    w.removeEventListener("resize", fn);
    v?.removeEventListener("resize", fn);
    v?.removeEventListener("scroll", fn);
  };
}
