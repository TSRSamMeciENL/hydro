// Accent color (odd/tasks/accent-color.md S1-S7): the user picks the app's primary and secondary colors in Ajustes,
// from the screenshot's palette or any color; each device keeps its own (localStorage) and the working/waiting states
// follow them. `main.ts` applies both roles before mounting, so the first paint already has them.
//
// No runtime imports: `ui/tests` imports this module directly and Node cannot resolve the extensionless imports Vite
// allows between lib modules. It is first-load code, so keep it small; the picker UI lives in the lazy Settings chunk.

/** "primary" drives the accent (working follows it); "secondary" drives "Te necesita" (waiting). */
export type AccentRole = "primary" | "secondary";

export interface Accent {
  name: string;
  hex: string;
}

/** The screenshot's eight swatches, lightened for the dark theme (S3); Violeta is the secondary's default (L4). */
export const ACCENTS: Accent[] = [
  { name: "Verde", hex: "#86d993" },
  { name: "Azul", hex: "#9ecaff" },
  { name: "Naranja", hex: "#ffb870" },
  { name: "Violeta", hex: "#c9b6ff" },
  { name: "Rosa", hex: "#ff9ec4" },
  { name: "Rojo", hex: "#ff8f84" },
  { name: "Celeste", hex: "#7fd4ec" },
  { name: "Amarillo", hex: "#f0d264" },
];

/** Today's blue stays the primary's default (S3); today's violet is the secondary's (S7). */
export const DEFAULT_ACCENT = "#9ecaff";
export const DEFAULT_SECONDARY = "#c9b6ff";

const DEFAULTS: Record<AccentRole, string> = { primary: DEFAULT_ACCENT, secondary: DEFAULT_SECONDARY };

/** One key per role: the PC and the phone are set apart, and so are the two colors (S5, S7). */
const KEYS: Record<AccentRole, string> = { primary: "hydro.accent", secondary: "hydro.accent2" };

/** The four tokens each role drives: base, on-color, container, on-container. */
const ROLES: Record<AccentRole, [string, string, string, string]> = {
  primary: ["--primary", "--on-primary", "--primary-container", "--on-primary-container"],
  secondary: ["--waiting", "--on-waiting", "--waiting-container", "--on-waiting-container"],
};

/** app.css's own values, returned exactly for each role's default so the default never changes a pixel. */
const DEFAULT_TOKENS: Record<AccentRole, Record<string, string>> = {
  primary: { "--primary": "#9ecaff", "--on-primary": "#003258", "--primary-container": "#00497d", "--on-primary-container": "#d1e4ff" },
  secondary: { "--waiting": "#c9b6ff", "--on-waiting": "#2a1659", "--waiting-container": "#352a5a", "--on-waiting-container": "#e9ddff" },
};

/** Only a `#rrggbb` color is accepted, trimmed and lowercased (S4). */
export function normalizeAccent(value: unknown): string | null {
  if (typeof value !== "string") return null;
  const v = value.trim().toLowerCase();
  return /^#[0-9a-f]{6}$/.test(v) ? v : null;
}

/** The swatch's name, else "Personalizado" (a free color). */
export function accentName(hex: string): string {
  const v = normalizeAccent(hex);
  return ACCENTS.find((a) => a.hex === v)?.name ?? "Personalizado";
}

/** This device's stored choice for `role`, else its default; a refused or garbage storage reads the default (S5). */
export function loadAccent(store: Pick<Storage, "getItem">, role: AccentRole = "primary"): string {
  try {
    return normalizeAccent(store.getItem(KEYS[role])) ?? DEFAULTS[role];
  } catch {
    return DEFAULTS[role];
  }
}

/** Remembers the choice on this device; the role's default or an invalid color forgets it, never throws (S5). */
export function saveAccent(store: Pick<Storage, "setItem" | "removeItem">, hex: string, role: AccentRole = "primary"): void {
  const v = normalizeAccent(hex);
  try {
    if (!v || v === DEFAULTS[role]) store.removeItem(KEYS[role]);
    else store.setItem(KEYS[role], v);
  } catch {
    // A refused localStorage only forgets the choice.
  }
}

function rgb(hex: string): [number, number, number] {
  return [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)) as [number, number, number];
}

function toHex(channels: number[]): string {
  return `#${channels.map((v) => Math.round(Math.min(255, Math.max(0, v))).toString(16).padStart(2, "0")).join("")}`;
}

/** Hue (0-360) and saturation/lightness (0-100) of a color. */
function hsl([r, g, b]: [number, number, number]): [number, number, number] {
  const [rn, gn, bn] = [r / 255, g / 255, b / 255];
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const d = max - min;
  const l = (max + min) / 2;
  const s = d === 0 ? 0 : d / (1 - Math.abs(2 * l - 1));
  let h = 0;
  if (d) {
    if (max === rn) h = ((gn - bn) / d) % 6;
    else if (max === gn) h = (bn - rn) / d + 2;
    else h = (rn - gn) / d + 4;
    h = (h * 60 + 360) % 360;
  }
  return [h, s * 100, l * 100];
}

function fromHsl(h: number, s: number, l: number): string {
  const c = (1 - Math.abs((2 * l) / 100 - 1)) * (s / 100);
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = l / 100 - c / 2;
  const [r, g, b] =
    h < 60 ? [c, x, 0] : h < 120 ? [x, c, 0] : h < 180 ? [0, c, x] : h < 240 ? [0, x, c] : h < 300 ? [x, 0, c] : [c, 0, x];
  return toHex([(r + m) * 255, (g + m) * 255, (b + m) * 255]);
}

function luminance(hex: string): number {
  const [r, g, b] = rgb(hex).map((v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** The readable tone on `bg` (hydro-design accessibility: 4.5:1): the light or the dark candidate, whichever
 * contrasts more, falling back to white or black when both are short (a mid-grey free color). */
function readable(bg: string, light: string, dark: string): string {
  const pick = contrast(light, bg) >= contrast(dark, bg) ? light : dark;
  if (contrast(pick, bg) >= 4.5) return pick;
  return contrast("#ffffff", bg) >= contrast("#000000", bg) ? "#ffffff" : "#000000";
}

/** The four tokens of `role` for `color`: the role's default returns app.css's own values exactly; any other color
 * keeps its hue and derives a dark or light on-color, a container and its on-container (S6, S7). */
export function accentTokens(color: string, role: AccentRole = "primary"): Record<string, string> {
  const v = normalizeAccent(color) ?? DEFAULTS[role];
  if (v === DEFAULTS[role]) return { ...DEFAULT_TOKENS[role] };
  const [h, s] = hsl(rgb(v));
  const container = fromHsl(h, s, 25);
  const [base, on, ctr, onCtr] = ROLES[role];
  return {
    [base]: v,
    [on]: readable(v, fromHsl(h, s, 95), fromHsl(h, s, 17)),
    [ctr]: container,
    [onCtr]: readable(container, fromHsl(h, s, 91), fromHsl(h, s, 12)),
  };
}

/** Sets the role's four tokens on `style`; the role's default (or an invalid color) removes them, leaving app.css's
 * own values in place (S1, S7). */
export function applyAccent(
  style: Pick<CSSStyleDeclaration, "setProperty" | "removeProperty">,
  color: string,
  role: AccentRole = "primary",
): void {
  const v = normalizeAccent(color);
  if (!v || v === DEFAULTS[role]) {
    for (const token of ROLES[role]) style.removeProperty(token);
    return;
  }
  const tokens = accentTokens(v, role);
  for (const token of ROLES[role]) style.setProperty(token, tokens[token]);
}
