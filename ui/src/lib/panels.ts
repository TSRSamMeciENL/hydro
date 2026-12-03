// Widths of the desktop side panels: bounds, dragging, keyboard resizing and the sizes saved in localStorage.

export type Side = "left" | "right";
export type View = "files" | "changes" | "history" | "prs";
type Store = Pick<Storage, "getItem" | "setItem">;

/** The console in the center never gets narrower than this. */
export const CENTER_MIN = 320;
/** Width of each resize handle. */
export const HANDLE = 6;
export const DEFAULTS = { left: 296, right: 540 };
/** The collapsed review panel: a slim rail of small icons whose labels (Archivos, Cambios, Historial, PRs) fit. */
export const RAIL = 52;
export const RAIL_ICON = 18;
/** The left panel folded to its rail (sidebar-redesign S2): project avatars on top, agent icons at the bottom. */
export const LEFT_RAIL = 52;
const LIMITS = { left: { min: 240, max: 420 }, right: { min: 360, max: Infinity } };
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

// The left panel's collapse (sidebar-redesign S2): a desktop window keeps one state for the wide layout and another for a
// half window, so the panel can be open full screen and folded at half. A phone (≤ 760 px) has no such panel at all.

/** The two desktop width classes that each remember their own panel state. */
export type DesktopClass = "wide" | "half";

/** The panel class of a window: wide from 1000 px, half from 761 px (App.svelte's own breakpoints), none on a phone. */
export function desktopClass(viewport: number): DesktopClass | null {
  if (viewport >= 1000) return "wide";
  if (viewport >= 761) return "half";
  return null;
}

/**
 * Where the desktop app's title bar starts (sidebar-redesign S10): at the left panel's right edge, so the panel reaches
 * the top of the frameless window and the bar holds the tabs, `+`, search and window buttons. A phone has no panel and
 * takes the whole width.
 */
export function titleBarLeft(o: { phone: boolean; rail: boolean; width: number }): number {
  if (o.phone) return 0;
  return o.rail ? LEFT_RAIL : o.width;
}

const leftKey = (c: DesktopClass) => `hydro.sidebar.${c}`;

/** Whether that class left the panel folded to the rail: open unless it saved "1". */
export function loadLeftCollapsed(store: Pick<Storage, "getItem">, c: DesktopClass): boolean {
  return store.getItem(leftKey(c)) === "1";
}

/** Saved per class, beside nothing else: the other class's entry is never touched. */
export function saveLeftCollapsed(store: Store, c: DesktopClass, collapsed: boolean): void {
  store.setItem(leftKey(c), collapsed ? "1" : "0");
}
