// Widths of the desktop side panels: bounds, dragging, keyboard resizing and the sizes saved in localStorage.

export type Side = "left" | "right";
export type View = "files" | "changes" | "history" | "prs";
type Store = Pick<Storage, "getItem" | "setItem">;

/** The console in the center never gets narrower than this. */
export const CENTER_MIN = 320;
/** Width of each resize handle. */
export const HANDLE = 6;
export const DEFAULTS = { left: 272, right: 540 };
/** The collapsed review panel: a slim rail of small icons. */
export const RAIL = 46;
export const RAIL_ICON = 18;
const LIMITS = { left: { min: 220, max: 400 }, right: { min: 360, max: Infinity } };
const KEYS: Record<Side, string> = { left: "hydro.leftWidth", right: "hydro.panelWidth" };
const VIEWS: View[] = ["files", "changes", "history", "prs"];

/** How wide one panel may be in a window `viewport` px wide while the other panel is `other` px wide. */
export function bounds(side: Side, viewport: number, other: number): { min: number; max: number } {
  const { min, max } = LIMITS[side];
  return { min, max: Math.max(min, Math.min(max, viewport - other - CENTER_MIN - 2 * HANDLE)) };
}

export function clampWidth(side: Side, width: number, viewport: number, other: number): number {
  const { min, max } = bounds(side, viewport, other);
  const w = Number.isFinite(width) ? width : DEFAULTS[side];
  return Math.round(Math.min(Math.max(w, min), max));
}

/** The width after dragging the handle from `startX` to `x`; the left panel's handle is on its right edge. */
export function dragWidth(side: Side, startWidth: number, startX: number, x: number): number {
  return side === "left" ? startWidth + x - startX : startWidth - (x - startX);
}

/** The width after a key on the focused handle, or null for keys that do not resize. */
export function keyResize(side: Side, width: number, key: string, shift: boolean, b: { min: number; max: number }): number | null {
  const step = shift ? 64 : 16;
  let next: number;
  if (key === "Home") next = b.min;
  else if (key === "End") next = b.max;
  else if (key === "ArrowLeft" || key === "ArrowRight") {
    const towardRight = key === "ArrowRight" ? 1 : -1;
    next = width + step * towardRight * (side === "left" ? 1 : -1);
  } else return null;
  return Math.min(Math.max(next, b.min), b.max);
}

function saved(store: Store, side: Side): number {
  const w = Number(store.getItem(KEYS[side]));
  return Number.isFinite(w) && w > 0 ? w : DEFAULTS[side];
}

export function loadWidths(store: Store): { left: number; right: number } {
  return { left: saved(store, "left"), right: saved(store, "right") };
}

export function saveWidth(store: Store, side: Side, width: number): void {
  store.setItem(KEYS[side], String(width));
}

/** The review tab the right panel shows; it used to be closable, so an empty value means none was chosen. */
export function loadPanelTab(store: Pick<Storage, "getItem">): View {
  const v = store.getItem("hydro.panel") as View | null;
  return v && VIEWS.includes(v) ? v : "changes";
}

const COLLAPSED = "hydro.panelCollapsed";

/** Clicking the open tab collapses the review panel so the console takes the space; any tab expands it on that tab. */
export function tabClick(state: { panel: View; collapsed: boolean }, tab: View): { panel: View; collapsed: boolean } {
  return { panel: tab, collapsed: !state.collapsed && state.panel === tab };
}

/** Collapsed unless the user expanded it: the console takes the space until a review tab is wanted. */
export function loadCollapsed(store: Pick<Storage, "getItem">): boolean {
  return store.getItem(COLLAPSED) !== "0";
}

/** Saved beside the width, which stays as it was for when the panel expands. */
export function saveCollapsed(store: Store, collapsed: boolean): void {
  store.setItem(COLLAPSED, collapsed ? "1" : "0");
}
