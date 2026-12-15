// "Diagnóstico de pantalla" (odd/tasks/browser-phone.md L18): the iPhone's home-screen app draws the page with a
// geometry a Chromium tab never shows — a viewport short of the screen, safe-area insets of its own, a visual
// viewport that may be scaled — and the owner can only report it with a screenshot. The phone's Ajustes shows these
// numbers, copyable, so the next test says "in the installed app innerWidth is X and the scale is Y" instead. The
// formatting is pure and pinned here; ScreenDiagnostics.svelte only reads window/document into a Measure.
import { test } from "node:test";
import assert from "node:assert/strict";
import { displayMode, iosVersion, screenLines, screenReport, type Measure } from "../src/lib/screenInfo.ts";

const IPHONE_UA =
  "Mozilla/5.0 (iPhone; CPU iPhone OS 26_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Mobile/15E148 Safari/604.1";
const IPAD_UA = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Safari/605.1.15";

/** An installed iPhone app: the whole screen, a 62/34 safe area and no scaling. */
function installed(over: Partial<Measure> = {}): Measure {
  return {
    mode: "standalone",
    userAgent: IPHONE_UA,
    inner: { width: 402, height: 874 },
    visual: { width: 402, height: 874, scale: 1 },
    client: { width: 402, height: 874 },
    scroll: { width: 402, height: 874 },
    screen: { width: 402, height: 874 },
    dpr: 3,
    insets: { top: 62, right: 0, bottom: 34, left: 0 },
    ...over,
  };
}

const line = (m: Measure, label: string) => screenLines(m).find(([l]) => l === label)?.[1];

test("the mode names the three windows Hydro runs in", () => {
  assert.equal(displayMode({ standalone: true, app: false }), "standalone");
  assert.equal(displayMode({ standalone: false, app: false }), "browser");
  // The Android app has its own window too: `display-mode` says nothing there, so it is named by what it is.
  assert.equal(displayMode({ standalone: false, app: true }), "app");
  assert.equal(displayMode({ standalone: true, app: true }), "app", "the app wins: its page is never a browser tab");
  assert.equal(line(installed(), "Modo"), "App instalada");
  assert.equal(line(installed({ mode: "browser" }), "Modo"), "Navegador");
  assert.equal(line(installed({ mode: "app" }), "Modo"), "App Android");
});

test("the iOS version comes from the user agent, and only there", () => {
  assert.equal(iosVersion(IPHONE_UA), "26.1");
  assert.equal(iosVersion("Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15"), "17.5");
  // iPadOS 13 and later say they are a Mac; a Mac with no touch is not iOS either.
  assert.equal(iosVersion(IPAD_UA), null);
  assert.equal(iosVersion("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36"), null);
  assert.equal(line(installed({ userAgent: IPAD_UA }), "iOS"), "—", "the row is always there, empty where it does not apply");
});

test("every number the owner needs is a labelled line, in Spanish", () => {
  const m = installed();
  assert.equal(line(m, "Ventana"), "402 × 874");
  assert.equal(line(m, "Área visible"), "402 × 874 · escala 1");
  assert.equal(line(m, "Página"), "402 × 874");
  assert.equal(line(m, "Contenido"), "402 × 874");
  assert.equal(line(m, "Pantalla"), "402 × 874");
  assert.equal(line(m, "Píxeles por punto"), "3");
  assert.equal(line(m, "Márgenes seguros"), "62 / 0 / 34 / 0", "arriba / derecha / abajo / izquierda");
});

test("a scaled page shows it: the visual viewport against the window and the layout viewport", () => {
  // The shape of a page iOS shrank to fit (browser-phone L18): the whole page is 0.88 of the screen, the layout is
  // wider than the window, and the strips at the right and the bottom are what nothing paints.
  const scaled = installed({ visual: { width: 402, height: 768, scale: 0.88 }, scroll: { width: 456, height: 874 } });
  assert.equal(line(scaled, "Área visible"), "402 × 768 · escala 0.88");
  assert.equal(line(scaled, "Contenido"), "456 × 874", "wider than the page is what a strip at the right means");
  assert.equal(screenReport(scaled).includes("escala 0.88"), true, "the copy keeps the scale");
});

test("numbers keep halves as halves and drop the floating noise", () => {
  const m = installed({ dpr: 2.5, insets: { top: 62.5, right: 0, bottom: 33.5, left: 0 } });
  assert.equal(line(m, "Píxeles por punto"), "2.5");
  assert.equal(line(m, "Márgenes seguros"), "62.5 / 0 / 33.5 / 0");
});

test("no visual viewport (an old WebView) says so instead of failing", () => {
  assert.equal(line(installed({ visual: null }), "Área visible"), "—");
});

test("the report is what the owner pastes: a titled block of label: value lines", () => {
  const report = screenReport(installed());
  const lines = report.split("\n");
  assert.equal(lines[0], "Hydro · diagnóstico de pantalla");
  for (const [label, value] of screenLines(installed())) assert.ok(report.includes(`${label}: ${value}`), `${label} is missing from the copy`);
  assert.equal(lines.filter((l) => l.includes(": ")).length, screenLines(installed()).length, "one line per value, nothing else");
});
