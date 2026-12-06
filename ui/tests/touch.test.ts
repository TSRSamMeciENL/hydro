// Touch on the phone console (phase 14, S1): a swipe scrolls back through the history of a plain shell, and taps and
// swipes still reach a TUI that asked for the mouse.
import { mock, test } from "node:test";
import assert from "node:assert/strict";
import { bindTouch, type TouchTerminal } from "../src/lib/touch.ts";

// Node has no DOM: just enough of it to record what bindTouch dispatches.
class FakeMouse {
  type: string;
  init: Record<string, number>;
  constructor(type: string, init: Record<string, number>) {
    this.type = type;
    this.init = init;
  }
}
Object.assign(globalThis, { MouseEvent: FakeMouse, WheelEvent: class extends FakeMouse {}, window: globalThis });

function setup(mouseTrackingMode: string, buffer: "normal" | "alternate", onLongPress?: () => void) {
  const handlers = new Map<string, (e: unknown) => void>();
  const sent: { type: string; deltaY?: number }[] = [];
  const screen = { dispatchEvent: (e: FakeMouse) => sent.push({ type: e.type, deltaY: e.init.deltaY }) };
  const host = {
    addEventListener: (type: string, fn: (e: unknown) => void) => handlers.set(type, fn),
    removeEventListener: (type: string) => handlers.delete(type),
    querySelector: () => screen,
  } as unknown as HTMLElement;
  const scrolled: number[] = [];
  const term: TouchTerminal = {
    modes: { mouseTrackingMode },
    buffer: { active: { type: buffer } },
    scrollLines: (n) => scrolled.push(n),
  };
  const unbind = bindTouch(host, term, onLongPress);
  const touch = (type: string, y: number) => {
    const t = { clientX: 100, clientY: y };
    handlers.get(type)!({ touches: type === "touchend" ? [] : [t], changedTouches: [t], preventDefault() {} });
  };
  /** A finger dragged from y0 to y1 in 8 px steps. */
  const swipe = (y0: number, y1: number) => {
    touch("touchstart", y0);
    for (let y = y0; y !== y1; y += Math.sign(y1 - y0) * 8) touch("touchmove", y);
    touch("touchmove", y1);
    touch("touchend", y1);
  };
  return { sent, scrolled, swipe, touch, unbind, handlers };
}

test("dragging down a plain shell scrolls its own history back, one line per notch (the S1 report)", () => {
  const t = setup("none", "normal");
  t.swipe(300, 396);
  assert.deepEqual(t.scrolled, [-1, -1, -1, -1], "4 notches of 24 px, upwards");
  assert.deepEqual(t.sent, [], "no wheel event: xterm 6 misreads synthetic wheels and would not scroll");
});

test("dragging up a plain shell scrolls back down towards the prompt", () => {
  const t = setup("none", "normal");
  t.swipe(400, 352);
  assert.deepEqual(t.scrolled, [1, 1]);
});

test("a TUI that asked for the mouse gets wheel events, not a scrolled buffer", () => {
  const t = setup("any", "alternate");
  t.swipe(300, 348);
  assert.deepEqual(t.scrolled, []);
  assert.deepEqual(t.sent, [
    { type: "wheel", deltaY: -1 },
    { type: "wheel", deltaY: -1 },
  ]);
});

test("a full-screen app without the mouse still gets wheel events (xterm turns them into arrow keys)", () => {
  const t = setup("none", "alternate");
  t.swipe(300, 324);
  assert.deepEqual(t.scrolled, []);
  assert.deepEqual(t.sent, [{ type: "wheel", deltaY: -1 }]);
});

test("a tap is a click for the TUI or the selection, and scrolls nothing", () => {
  for (const [mode, buffer] of [["none", "normal"], ["any", "alternate"]] as const) {
    const t = setup(mode, buffer);
    t.touch("touchstart", 300);
    t.touch("touchend", 303);
    assert.deepEqual(t.sent.map((e) => e.type), ["mousedown", "mouseup"]);
    assert.deepEqual(t.scrolled, []);
  }
});

test("the mode is read at each swipe, so a TUI starting or leaving later is followed", () => {
  const modes = { mouseTrackingMode: "none" };
  const t = setup("none", "normal");
  // Rebind on a terminal whose mode changes after binding.
  t.unbind();
  const handlers = t.handlers;
  assert.equal(handlers.size, 0, "unbind removes every listener");
  const scrolled: number[] = [];
  const sent: string[] = [];
  const host = {
    addEventListener: (type: string, fn: (e: unknown) => void) => handlers.set(type, fn),
    removeEventListener: (type: string) => handlers.delete(type),
    querySelector: () => ({ dispatchEvent: (e: FakeMouse) => sent.push(e.type) }),
  } as unknown as HTMLElement;
  bindTouch(host, { modes, buffer: { active: { type: "normal" } }, scrollLines: (n) => scrolled.push(n) });
  const drag = () => {
    for (const [type, y] of [["touchstart", 300], ["touchmove", 324], ["touchend", 324]] as const) {
      const p = { clientX: 1, clientY: y };
      handlers.get(type)!({ touches: [p], changedTouches: [p], preventDefault() {} });
    }
  };
  drag();
  modes.mouseTrackingMode = "drag";
  drag();
  assert.deepEqual(scrolled, [-1]);
  assert.deepEqual(sent, ["wheel"]);
});

// Copy on the phone (odd/tasks/remote-clipboard.md S2b): holding a finger still opens the console's text to copy.
test("holding a finger still for half a second is a long press, not a click", () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    let pressed = 0;
    const t = setup("any", "alternate", () => pressed++);
    t.touch("touchstart", 300);
    mock.timers.tick(499);
    assert.equal(pressed, 0);
    mock.timers.tick(1);
    assert.equal(pressed, 1);
    t.touch("touchend", 302);
    assert.deepEqual(t.sent, [], "the TUI gets no click for it");
  } finally {
    mock.timers.reset();
  }
});

test("a tap, or a finger that moves, is never a long press", () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    let pressed = 0;
    const t = setup("none", "normal", () => pressed++);
    t.touch("touchstart", 300);
    t.touch("touchend", 300);
    mock.timers.tick(1000);
    t.touch("touchstart", 300);
    t.touch("touchmove", 330);
    mock.timers.tick(1000);
    t.touch("touchend", 330);
    assert.equal(pressed, 0);
    assert.deepEqual(t.sent.map((e) => e.type), ["mousedown", "mouseup"]);
  } finally {
    mock.timers.reset();
  }
});
