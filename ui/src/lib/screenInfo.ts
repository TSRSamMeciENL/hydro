// "Diagnóstico de pantalla" (odd/tasks/browser-phone.md L18): the numbers the owner's next iPhone test has to report.
// A home-screen app and a Safari tab on the same page get different viewports — an iOS 18 iPhone 16 Pro measured
// 402 × 812 in the app against 402 × 678 in the tab (OpenPWA device test, 2026-10-20, N13/N03) — and iOS 26 adds its
// own broken geometry on top (WebKit 323403: the layout box stops short of `screen.height`; 323322: a phantom
// keyboard-sized inset after a resume). A screenshot cannot say which of them is wrong, so the phone's Ajustes shows
// these values instead. Pure: ScreenDiagnostics.svelte reads window/document into a `Measure`.

/** Which window the page runs in: the installed iPhone home-screen app, a browser tab, or the Android app. */
export type Mode = "standalone" | "browser" | "app";

/** A width and a height in CSS pixels, as the page reports them. */
export interface Size {
  width: number;
  height: number;
}

/** `env(safe-area-inset-*)`, read from a probe element (a page cannot read the variables from JavaScript). */
export interface Insets {
  top: number;
  right: number;
  bottom: number;
  left: number;
}

/** Everything the diagnostic shows, as the page measured it. */
export interface Measure {
  mode: Mode;
  userAgent: string;
  /** `innerWidth × innerHeight`: the window the page is laid out in. */
  inner: Size;
  /** `visualViewport`, null where the browser has none. */
  visual: { width: number; height: number; scale: number } | null;
  /** `documentElement.clientWidth/clientHeight`: the page's own box. */
  client: Size;
  /** `documentElement.scrollWidth/scrollHeight`: anything larger than `client` overflows. */
  scroll: Size;
  /** `screen.width/height`. */
  screen: Size;
  dpr: number;
  insets: Insets;
}

/** The mode, decided the way `pwa.ts` decides it: the app first, then `display-mode`/`navigator.standalone`. */
export function displayMode(o: { standalone: boolean; app: boolean }): Mode {
  return o.app ? "app" : o.standalone ? "standalone" : "browser";
}

const MODE_WORDS: Record<Mode, string> = { standalone: "App instalada", browser: "Navegador", app: "App Android" };

/** The iOS version the user agent names ("26.1"), or null: iPadOS 13+ claims to be a Mac and names no version. */
export function iosVersion(userAgent: string): string | null {
  const m = /(?:iPhone )?OS (\d+)[_.](\d+)/.exec(userAgent);
  return m && /iPhone|iPad|iPod/.test(userAgent) ? `${m[1]}.${m[2]}` : null;
}

/** A measured number: whole pixels stay whole, a scale keeps two decimals, no floating noise. */
const n = (value: number): string => String(Math.round(value * 100) / 100);

const pair = (s: Size): string => `${n(s.width)} × ${n(s.height)}`;

/** The rows of the diagnostic, in the order the owner reads them: first what the window is, then what is wrong with it. */
export function screenLines(m: Measure): [string, string][] {
  return [
    ["Modo", MODE_WORDS[m.mode]],
    ["iOS", iosVersion(m.userAgent) ?? "—"],
    ["Ventana", pair(m.inner)],
    ["Área visible", m.visual ? `${pair(m.visual)} · escala ${n(m.visual.scale)}` : "—"],
    ["Página", pair(m.client)],
    ["Contenido", pair(m.scroll)],
    ["Pantalla", pair(m.screen)],
    ["Píxeles por punto", n(m.dpr)],
    ["Márgenes seguros", `${n(m.insets.top)} / ${n(m.insets.right)} / ${n(m.insets.bottom)} / ${n(m.insets.left)}`],
  ];
}

/** The report "Copiar" puts on the clipboard: a titled `label: value` block, pasted into the issue as it is. */
export function screenReport(m: Measure): string {
  return ["Hydro · diagnóstico de pantalla", ...screenLines(m).map(([label, value]) => `${label}: ${value}`)].join("\n");
}
