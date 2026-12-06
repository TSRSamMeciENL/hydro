/** Finger travel that counts as one wheel notch. */
const WHEEL_STEP = 24;
/** Movement below this is still a tap. */
const TAP_SLOP = 10;
/** A still finger held this long is a long press (odd/tasks/remote-clipboard.md S2b). */
const LONG_PRESS = 500;

/** The part of xterm's Terminal that touch handling reads. */
export interface TouchTerminal {
  readonly modes: { readonly mouseTrackingMode: string };
  readonly buffer: { readonly active: { readonly type: string } };
  scrollLines(amount: number): void;
}

/**
 * xterm.js does not turn touches into mouse input, so TUIs (Pi, htop, vim with mouse) never see taps.
 * This takes over touch on the terminal: a tap becomes a mouse click and a vertical swipe becomes wheel
 * notches, both dispatched to xterm so it encodes them for whatever mouse protocol the app enabled.
 * When no app asked for the mouse, a swipe on the normal buffer scrolls its history directly: xterm 6 reads a
 * synthetic wheel's legacy `wheelDeltaY`, which Chromium fills with the wrong sign and scale, so it would not scroll.
 */
export function bindTouch(host: HTMLElement, term: TouchTerminal, onLongPress?: () => void): () => void {
  let start: { x: number; y: number } | null = null;
  let lastY = 0;
  let moved = false;
  /** A finger held still: `onLongPress` runs instead of the tap's click. */
  let held: ReturnType<typeof setTimeout> | undefined;
  let pressed = false;

  const target = () => host.querySelector<HTMLElement>(".xterm-screen");

  const mouse = (type: string, x: number, y: number, buttons: number) =>
    target()?.dispatchEvent(
      new MouseEvent(type, { bubbles: true, cancelable: true, view: window, clientX: x, clientY: y, button: 0, buttons }),
    );

  const wheel = (x: number, y: number, dir: number) => {
    if (term.modes.mouseTrackingMode === "none" && term.buffer.active.type === "normal") return term.scrollLines(dir);
    target()?.dispatchEvent(
      new WheelEvent("wheel", { bubbles: true, cancelable: true, clientX: x, clientY: y, deltaY: dir, deltaMode: WheelEvent.DOM_DELTA_LINE }),
    );
  };

  const onStart = (e: TouchEvent) => {
    if (e.touches.length !== 1) return;
    const t = e.touches[0];
    start = { x: t.clientX, y: t.clientY };
    lastY = t.clientY;
    moved = false;
    pressed = false;
    clearTimeout(held);
    if (onLongPress) {
      held = setTimeout(() => {
        pressed = true;
        onLongPress();
      }, LONG_PRESS);
    }
    // No compatibility mouse events, no focus on xterm's textarea (it would open the keyboard).
    e.preventDefault();
  };

  const onMove = (e: TouchEvent) => {
    if (!start) return;
    e.preventDefault();
    const t = e.touches[0];
    if (Math.hypot(t.clientX - start.x, t.clientY - start.y) > TAP_SLOP) {
      moved = true;
      clearTimeout(held);
    }
    // Finger up = content moves up = wheel down.
    while (Math.abs(lastY - t.clientY) >= WHEEL_STEP) {
      const dir = Math.sign(lastY - t.clientY);
      wheel(t.clientX, t.clientY, dir);
      lastY -= dir * WHEEL_STEP;
    }
  };

  const onEnd = (e: TouchEvent) => {
    if (!start) return;
    e.preventDefault();
    clearTimeout(held);
    if (!moved && !pressed) {
      const t = e.changedTouches[0];
      mouse("mousedown", t.clientX, t.clientY, 1);
      mouse("mouseup", t.clientX, t.clientY, 0);
    }
    start = null;
  };

  const opts = { passive: false, capture: true } as const;
  host.addEventListener("touchstart", onStart, opts);
  host.addEventListener("touchmove", onMove, opts);
  host.addEventListener("touchend", onEnd, opts);
  host.addEventListener("touchcancel", onEnd, opts);
  return () => {
    clearTimeout(held);
    host.removeEventListener("touchstart", onStart, opts);
    host.removeEventListener("touchmove", onMove, opts);
    host.removeEventListener("touchend", onEnd, opts);
    host.removeEventListener("touchcancel", onEnd, opts);
  };
}
