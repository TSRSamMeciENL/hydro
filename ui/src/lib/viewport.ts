// The pairing form's own scrolling (odd/tasks/browser-phone.md L15 bug 1): iOS lets the keyboard cover the page instead
// of resizing it, so a field it hides has to be brought back above it — inside the form, never by scrolling the page.
// Used by `LinkMachine.svelte` only; kept out of every first load.

/** What the browser reports of the form and of the field being typed in, in client coordinates. */
export interface RevealBox {
  scrollTop: number;
  containerTop: number;
  containerBottom: number;
  fieldTop: number;
  fieldBottom: number;
  /** Kept clear around the field; 12 px unless the form asks for more. */
  margin?: number;
}

/**
 * The `scrollTop` that keeps `field` inside `container`: a field the keyboard covers goes up until its bottom (plus the
 * margin) sits at the container's bottom, one above the form's start comes back down, and a field already in view
 * moves nothing. A field taller than the container wins with its bottom, so its first line stays reachable.
 */
export function revealTop(o: RevealBox): number {
  const margin = o.margin ?? 12;
  const behind = o.fieldBottom + margin - o.containerBottom;
  if (behind > 0) return o.scrollTop + behind;
  const above = o.containerTop + margin - o.fieldTop;
  if (above > 0) return Math.max(0, o.scrollTop - above);
  return o.scrollTop;
}

/** Scrolls the form's own box (never the page) so the field the owner is typing in is visible above the keyboard. */
export function revealInScroller(scroller: HTMLElement, field: Element, margin = 12): void {
  const box = scroller.getBoundingClientRect();
  const at = field.getBoundingClientRect();
  const top = revealTop({ scrollTop: scroller.scrollTop, containerTop: box.top, containerBottom: box.bottom, fieldTop: at.top, fieldBottom: at.bottom, margin });
  if (top !== scroller.scrollTop) scroller.scrollTop = top;
}
