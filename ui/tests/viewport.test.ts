// The pairing screen's fields (odd/tasks/browser-phone.md L15 bug 1): iOS lets the keyboard cover the page instead of
// resizing it, so the field the owner types in has to be scrolled above it — inside the form, never by the page.
import { test } from "node:test";
import assert from "node:assert/strict";
import { revealInScroller, revealTop } from "../src/lib/viewport.ts";

test("a field the keyboard covers scrolls up until it sits above it", () => {
  // A 500 px container (the visible part with the keyboard up), a field whose bottom is behind the keyboard.
  const top = revealTop({ scrollTop: 0, containerTop: 0, containerBottom: 500, fieldTop: 470, fieldBottom: 518, margin: 16 });
  assert.equal(top, 34, "the field's bottom plus its margin ends at the container's bottom");
});

test("a field already in view does not move the form", () => {
  assert.equal(revealTop({ scrollTop: 40, containerTop: 0, containerBottom: 500, fieldTop: 380, fieldBottom: 428 }), 40);
  assert.equal(revealTop({ scrollTop: 0, containerTop: 0, containerBottom: 844, fieldTop: 700, fieldBottom: 748 }), 0, "a 844 px screen with no keyboard");
});

test("a field above the form's start scrolls back up, never past the top", () => {
  assert.equal(revealTop({ scrollTop: 120, containerTop: 0, containerBottom: 500, fieldTop: 4, fieldBottom: 52, margin: 16 }), 108);
  assert.equal(revealTop({ scrollTop: 10, containerTop: 0, containerBottom: 500, fieldTop: 2, fieldBottom: 50, margin: 16 }), 0);
  assert.equal(revealTop({ scrollTop: 120, containerTop: 0, containerBottom: 500, fieldTop: 60, fieldBottom: 108, margin: 16 }), 120, "a field with its margin intact stays put");
});

test("a field taller than the container keeps its top under the header", () => {
  const top = revealTop({ scrollTop: 0, containerTop: 0, containerBottom: 200, fieldTop: 190, fieldBottom: 400, margin: 12 });
  assert.equal(top, 212, "the bottom wins: the field's first line stays reachable and the rest scrolls");
});

test("the form itself scrolls, with its own edges, not the page", () => {
  // The scroller and the field as the browser reports them; the field's bottom is 24 px behind the keyboard.
  const scroller = { scrollTop: 0, getBoundingClientRect: () => ({ top: 0, bottom: 500 }) };
  const field = { getBoundingClientRect: () => ({ top: 460, bottom: 508 }) };
  revealInScroller(scroller as unknown as HTMLElement, field as unknown as Element, 16);
  assert.equal(scroller.scrollTop, 24, "scrolled by the overlap plus the margin, in the form's own box");
});
