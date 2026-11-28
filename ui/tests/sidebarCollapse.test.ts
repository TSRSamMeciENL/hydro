// The left panel's collapse (odd/tasks/sidebar-redesign.md S2): a 52 px rail on a wide window and on a half window
// (761-999 px), each width class keeping its own saved state, and never on a phone.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { bounds, DEFAULTS, desktopClass, LEFT_RAIL, loadLeftCollapsed, saveLeftCollapsed } from "../src/lib/panels.ts";

/** An in-memory stand-in for localStorage. */
function store(initial: Record<string, string> = {}) {
  const data = new Map(Object.entries(initial));
  return {
    data,
    getItem: (k: string) => data.get(k) ?? null,
    setItem: (k: string, v: string) => void data.set(k, v),
  };
}

const src = (file: string) => readFileSync(new URL(`../src/lib/${file}`, import.meta.url), "utf8");

test("a wide window and a half window have a collapsible panel; a phone has none", () => {
  assert.equal(desktopClass(1440), "wide");
  assert.equal(desktopClass(1000), "wide", "the wide layout starts at 1000 px");
  assert.equal(desktopClass(999), "half");
  assert.equal(desktopClass(960), "half", "half of a 1920 px monitor");
  assert.equal(desktopClass(761), "half");
  assert.equal(desktopClass(760), null, "the phone layout takes over at 760 px");
  assert.equal(desktopClass(390), null);
});

test("the panel is open unless that width class collapsed it, and the two classes never share one state", () => {
  const s = store();
  assert.equal(loadLeftCollapsed(s, "wide"), false, "open by default");
  assert.equal(loadLeftCollapsed(s, "half"), false);
  saveLeftCollapsed(s, "wide", true);
  assert.equal(loadLeftCollapsed(s, "wide"), true);
  assert.equal(loadLeftCollapsed(s, "half"), false, "collapsed full screen says nothing about half screen");
  saveLeftCollapsed(s, "half", false);
  saveLeftCollapsed(s, "wide", false);
  assert.deepEqual([loadLeftCollapsed(s, "wide"), loadLeftCollapsed(s, "half")], [false, false]);
  assert.equal(s.getItem("hydro.sidebar.wide"), "0", "the open state is written too, not only the collapsed one");
  assert.equal(s.getItem("hydro.sidebar.half"), "0");
});

test("saving one class leaves the other one's entry exactly as it was", () => {
  const s = store({ "hydro.sidebar.half": "1" });
  saveLeftCollapsed(s, "wide", true);
  assert.equal(s.getItem("hydro.sidebar.half"), "1");
  assert.equal(loadLeftCollapsed(s, "half"), true);
});

test("the rail is 52 px and the open panel is 296 px, resizable between 240 and 420 px", () => {
  assert.equal(LEFT_RAIL, 52);
  assert.equal(DEFAULTS.left, 296);
  assert.deepEqual(bounds("left", 1440, 540), { min: 240, max: 420 });
});

test("the phone path is unchanged: no width class, and no collapse control in the phone screens", () => {
  assert.equal(desktopClass(760), null);
  assert.equal(desktopClass(360), null);
  for (const file of ["PhoneMachines.svelte", "PhoneProjects.svelte", "PhoneProject.svelte"]) {
    assert.doesNotMatch(src(file), /Contraer el panel lateral|Expandir el panel lateral/, `${file} is a phone screen`);
  }
});

test("the panel's collapse button and the rail's expand button name themselves for a screen reader", () => {
  const sidebar = src("Sidebar.svelte");
  assert.match(sidebar, /aria-label="Contraer el panel lateral \(Ctrl\+Shift\+B\)"/);
  assert.match(sidebar, /aria-label="Expandir el panel lateral \(Ctrl\+Shift\+B\)"/);
  assert.match(sidebar, /title="Contraer el panel lateral · Ctrl\+Shift\+B"/);
  assert.match(sidebar, /title="Expandir el panel lateral · Ctrl\+Shift\+B"/);
});

test("every rail button carries an aria-label and a title, so an avatar is never an unlabelled glyph", () => {
  const rail = src("SidebarRail.svelte");
  const buttons = [...rail.matchAll(/<button\b[^>]*>/g)].map((m) => m[0]);
  assert.ok(buttons.length >= 4, `the rail draws buttons (found ${buttons.length})`);
  for (const b of buttons) {
    assert.match(b, /aria-label=/, b);
    assert.match(b, /title=/, b);
  }
});
