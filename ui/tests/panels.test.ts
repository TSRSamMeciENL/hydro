import { test } from "node:test";
import assert from "node:assert/strict";
import { bounds, CENTER_MIN, clampWidth, DEFAULTS, dragWidth, keyResize, loadCollapsed, loadPanelTab, loadWidths, saveCollapsed, saveWidth, tabClick } from "../src/lib/panels.ts";

/** An in-memory stand-in for localStorage. */
function store(initial: Record<string, string> = {}) {
  const data = new Map(Object.entries(initial));
  return {
    data,
    getItem: (k: string) => data.get(k) ?? null,
    setItem: (k: string, v: string) => void data.set(k, v),
  };
}

test("the left panel stays between its min and max", () => {
  const b = bounds("left", 1440, 540);
  assert.equal(clampWidth("left", 50, 1440, 540), b.min);
  assert.equal(clampWidth("left", 5000, 1440, 540), b.max);
  assert.equal(clampWidth("left", 300, 1440, 540), 300);
});

test("the right panel can grow only while the console keeps its minimum width", () => {
  const b = bounds("right", 1440, 296);
  assert.ok(b.max <= 1440 - 296 - CENTER_MIN, `max ${b.max} leaves room for the console`);
  assert.equal(clampWidth("right", 5000, 1440, 296), b.max);
  assert.equal(clampWidth("right", 10, 1440, 296), b.min);
  assert.equal(clampWidth("right", 600, 1440, 296), 600);
  // On a window too small for both bounds the minimum wins over the maximum (bounds never returns max < min).
  assert.equal(clampWidth("right", 900, 1000, 400), bounds("right", 1000, 400).max);
});

test("widths are rounded and non-numbers fall back to the default", () => {
  assert.equal(clampWidth("left", 300.6, 1440, 540), 301);
  assert.equal(clampWidth("left", NaN, 1440, 540), DEFAULTS.left);
});

// S4 of the sidebar redesign: the left panel is 296 px by default and resizable 240-420 px.
test("the left panel's own bounds are 240-420 px with a 296 px default", () => {
  assert.deepEqual(DEFAULTS, { left: 296, right: 296 }, "both side panels share the 296 px default (S8)");
  assert.deepEqual(bounds("left", 1440, 540), { min: 240, max: 420 });
  assert.equal(clampWidth("left", 240, 1440, 540), 240);
  assert.equal(clampWidth("left", 420, 1440, 540), 420);
  // A half window still leaves the panel its 296 px and the console its own minimum.
  assert.deepEqual(bounds("left", 960, 0), { min: 240, max: 420 });
  assert.equal(clampWidth("left", 296, 960, 0), 296, "half of a 1920 px monitor leaves the panel its 296 px");
});

test("dragging moves the handle with the pointer: left grows to the right, right grows to the left", () => {
  assert.equal(dragWidth("left", 296, 100, 140), 336);
  assert.equal(dragWidth("right", 540, 900, 860), 580);
});

test("arrow keys on a focused handle move it 16 px, 64 px with Shift; Home/End jump to the bounds", () => {
  const b = { min: 240, max: 420 };
  assert.equal(keyResize("left", 300, "ArrowRight", false, b), 316);
  assert.equal(keyResize("left", 300, "ArrowLeft", true, b), 240, "clamped at the new 240 px minimum");
  assert.equal(keyResize("right", 300, "ArrowLeft", false, b), 316, "right panel grows when its handle moves left");
  assert.equal(keyResize("right", 300, "ArrowRight", false, b), 284);
  assert.equal(keyResize("left", 395, "ArrowRight", true, b), 420, "never past the max");
  assert.equal(keyResize("left", 230, "ArrowLeft", true, b), 240, "never below the min");
  assert.equal(keyResize("left", 300, "Home", false, b), 240);
  assert.equal(keyResize("left", 300, "End", false, b), 420);
  assert.equal(keyResize("left", 300, "Enter", false, b), null, "other keys are left alone");
});

test("saved widths are restored, keeping the right panel width saved before this redesign", () => {
  assert.deepEqual(loadWidths(store({ "hydro.leftWidth": "300", "hydro.panelWidth": "816" })), { left: 300, right: 816 });
});

test("missing or broken saved widths fall back to the defaults", () => {
  assert.deepEqual(loadWidths(store()), DEFAULTS);
  assert.deepEqual(loadWidths(store({ "hydro.leftWidth": "abc", "hydro.panelWidth": "0" })), DEFAULTS);
});

test("saving a width stores it for its own side only", () => {
  const s = store({ "hydro.panelWidth": "600" });
  saveWidth(s, "left", 310);
  assert.equal(s.getItem("hydro.leftWidth"), "310");
  assert.equal(s.getItem("hydro.panelWidth"), "600");
  saveWidth(s, "right", 700);
  assert.deepEqual(loadWidths(s), { left: 310, right: 700 });
});

test("the right panel reopens on the last tab, Changes when none was saved", () => {
  assert.equal(loadPanelTab(store({ "hydro.panel": "history" })), "history");
  assert.equal(loadPanelTab(store({ "hydro.panel": "" })), "changes", "closed panel from before the redesign");
  assert.equal(loadPanelTab(store({ "hydro.panel": "bogus" })), "changes");
  assert.equal(loadPanelTab(store()), "changes");
});

test("clicking the open tab collapses the review panel; any tab expands it again on that tab", () => {
  assert.deepEqual(tabClick({ panel: "changes", collapsed: false }, "changes"), { panel: "changes", collapsed: true });
  assert.deepEqual(tabClick({ panel: "changes", collapsed: false }, "files"), { panel: "files", collapsed: false }, "another tab switches");
  assert.deepEqual(tabClick({ panel: "changes", collapsed: true }, "changes"), { panel: "changes", collapsed: false });
  assert.deepEqual(tabClick({ panel: "changes", collapsed: true }, "history"), { panel: "history", collapsed: false });
});

test("the collapsed state is saved beside the widths and restored, collapsed when nothing was saved", () => {
  const s = store({ "hydro.panelWidth": "700" });
  assert.equal(loadCollapsed(s), true, "no saved choice: the console takes the space");
  saveCollapsed(s, false);
  assert.equal(loadCollapsed(s), false, "an expanded panel stays expanded");
  assert.deepEqual(loadWidths(s), { left: DEFAULTS.left, right: 700 }, "the saved width is kept for when it expands");
  saveCollapsed(s, true);
  assert.equal(loadCollapsed(s), true);
  assert.equal(s.data.get("hydro.panelCollapsed"), "1");
  assert.equal(loadCollapsed(store({ "hydro.panelCollapsed": "bogus" })), true, "an unreadable value counts as no choice");
});
