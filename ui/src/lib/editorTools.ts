// The editor's pure helpers (design/hydro-compact 06 and 08): lines and columns, go to line, find, what the status bar
// says, which body a view answer gets, and the monospace arithmetic the overlay gutter uses. Lazy: only the editor
// imports it. Nothing here may value-import another module (ui tests import it straight from Node).

/** The offset where each line begins; a text ending in a newline has an empty last line. */
export function lineStarts(text: string): number[] {
  const starts = [0];
  for (let at = text.indexOf("\n"); at !== -1; at = text.indexOf("\n", at + 1)) starts.push(at + 1);
  return starts;
}

/** The index of the line holding `offset` (binary search over `lineStarts`). */
export function lineIndex(starts: readonly number[], offset: number): number {
  let lo = 0;
  let hi = starts.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (starts[mid] <= offset) lo = mid;
    else hi = mid - 1;
  }
  return lo;
}

/** A 1-based line and column (in characters, as the textarea counts them). */
export function position(starts: readonly number[], offset: number): { line: number; col: number } {
  const i = lineIndex(starts, offset);
  return { line: i + 1, col: offset - starts[i] + 1 };
}

/** The offset of a 1-based line and column, both clamped: a column past the end stops at the end of that line. */
export function lineOffset(text: string, starts: readonly number[], line: number, col: number): number {
  const i = Math.min(Math.max(line, 1), starts.length) - 1;
  const end = i + 1 < starts.length ? starts[i + 1] - 1 : text.length;
  return Math.min(starts[i] + Math.max(col, 1) - 1, end);
}

export type Goto = { line: number; col: number | null } | { error: string };

/** What the go-to-line box asks for: `12`, `12:5` or `12,5`; null while nothing is typed. */
export function parseGoto(input: string, lines: number): Goto | null {
  const s = input.trim();
  if (!s) return null;
  const m = /^(\d+)(?:[:,](\d+))?$/.exec(s);
  if (!m) return { error: "Escribe un número de línea, o línea:columna." };
  const line = Number(m[1]);
  if (line < 1 || line > lines) return { error: `La línea ${line} está fuera de rango: de 1 a ${lines}.` };
  if (m[2] === undefined) return { line, col: null };
  const col = Number(m[2]);
  if (col < 1) return { error: `La columna ${col} está fuera de rango: 1 o más.` };
  return { line, col };
}

export interface FindOptions {
  caseSensitive: boolean;
  wholeWord: boolean;
}

/** Enough to say "n of 20000+" without building an unbounded list for a one-letter query in a 2 MiB file. */
export const FIND_LIMIT = 20000;

const WORD = /[\p{L}\p{N}\p{M}_]/u;

/**
 * Where `query` starts in `text`, as literal text (never a pattern), left to right without overlaps. Any case unless
 * asked; whole word means no letter, digit or `_` touches either end.
 */
export function findAll(text: string, query: string, opts: FindOptions, limit = FIND_LIMIT): number[] {
  if (!query) return [];
  const escaped = query.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const re = new RegExp(escaped, opts.caseSensitive ? "g" : "gi");
  const found: number[] = [];
  for (let m = re.exec(text); m !== null && found.length < limit; m = re.exec(text)) {
    const start = m.index;
    const end = start + m[0].length;
    if (opts.wholeWord && ((start > 0 && WORD.test(text[start - 1])) || (end < text.length && WORD.test(text[end])))) {
      re.lastIndex = start + 1;
      continue;
    }
    found.push(start);
  }
  return found;
}

/** "6 of 8", "1 of 20000+", "No results", or nothing before a query is typed. */
export function findLabel(index: number, total: number, limit: number, query: string): string {
  if (!query) return "";
  if (total === 0) return "Sin resultados";
  const of = total >= limit ? `${total}+` : `${total}`;
  return index < 0 ? `${of} encontrados` : `${index + 1} de ${of}`;
}

/** The next (or previous) match, wrapping at either end; -1 when there are none. */
export function stepMatch(index: number, total: number, back: boolean): number {
  if (total === 0) return -1;
  if (index < 0) return back ? total - 1 : 0;
  return (index + (back ? total - 1 : 1)) % total;
}

/** The match at or after the caret (the first one past the end): after an edit the caret is where the edit was, so
 * the match being looked at stays current. */
export function currentMatch(found: readonly number[], caret: number): number {
  if (!found.length) return -1;
  let lo = 0;
  let hi = found.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (found[mid] < caret) lo = mid + 1;
    else hi = mid;
  }
  return lo === found.length ? 0 : lo;
}

export type Eol = "LF" | "CRLF";

/** The newlines a save keeps: CRLF only when most of the file's newlines are CRLF (the rule `forSave` applies). */
export function detectEol(raw: string): Eol {
  const crlf = (raw.match(/\r\n/g) ?? []).length;
  const lf = (raw.match(/\n/g) ?? []).length - crlf;
  return crlf > lf ? "CRLF" : "LF";
}

export interface Indent {
  tabs: boolean;
  size: number;
}

/**
 * The indentation a file uses, from its first lines: tabs when more lines start with a tab than with spaces, else the
 * most common step between neighbouring lines (a doc comment's single space is not a step); 4 spaces by default.
 */
export function detectIndent(text: string, maxLines = 10000): Indent {
  let tabbed = 0;
  let spaced = 0;
  let prev = 0;
  const steps = new Map<number, number>();
  let start = 0;
  for (let n = 0; n < maxLines && start <= text.length; n++) {
    const nl = text.indexOf("\n", start);
    const end = nl === -1 ? text.length : nl;
    let w = 0;
    while (start + w < end && text[start + w] === " ") w++;
    const first = text[start + w];
    if (start + w < end && first !== "\r") {
      if (first === "\t" && w === 0) tabbed++;
      else {
        if (w > 0) spaced++;
        const step = Math.abs(w - prev);
        if (step >= 2 && step <= 8) steps.set(step, (steps.get(step) ?? 0) + 1);
        prev = w;
      }
    }
    if (nl === -1) break;
    start = nl + 1;
  }
  if (tabbed > spaced) return { tabs: true, size: 4 };
  let size = 4;
  let best = 0;
  for (const [step, count] of steps) {
    if (count > best || (count === best && step < size)) {
      size = step;
      best = count;
    }
  }
  return { tabs: false, size };
}

export function indentLabel(indent: Indent): string {
  return indent.tabs ? `Tabulación: ${indent.size}` : `Espacios: ${indent.size}`;
}

const LANGUAGES: Record<string, string> = {
  ts: "TypeScript", tsx: "TypeScript JSX", mts: "TypeScript", cts: "TypeScript",
  js: "JavaScript", jsx: "JavaScript JSX", mjs: "JavaScript", cjs: "JavaScript",
  svelte: "Svelte", vue: "Vue", rs: "Rust", py: "Python", go: "Go", java: "Java", kt: "Kotlin", cs: "C#",
  c: "C", h: "C", cpp: "C++", hpp: "C++", cc: "C++", swift: "Swift", rb: "Ruby", php: "PHP", lua: "Lua",
  md: "Markdown", markdown: "Markdown", json: "JSON", jsonc: "JSON con comentarios", toml: "TOML", yaml: "YAML",
  yml: "YAML", xml: "XML", html: "HTML", htm: "HTML", css: "CSS", scss: "SCSS", sql: "SQL", csv: "CSV",
  sh: "Script de shell", bash: "Script de shell", zsh: "Script de shell", ps1: "PowerShell", bat: "Batch", cmd: "Batch",
  ini: "Ini", conf: "Propiedades", txt: "Texto sin formato", log: "Registro", svg: "XML", lock: "Lock",
};
const NAMED: Record<string, string> = {
  dockerfile: "Dockerfile", makefile: "Makefile", "cargo.lock": "TOML", ".gitignore": "Ignore",
  ".dockerignore": "Ignore", ".env": "Properties", ".editorconfig": "EditorConfig",
};

/** The status bar's language, from the file name (the same names VS Code shows). */
export function languageName(path: string): string {
  const name = path.slice(path.lastIndexOf("/") + 1).toLowerCase();
  if (NAMED[name]) return NAMED[name];
  const dot = name.lastIndexOf(".");
  return (dot > 0 && LANGUAGES[name.slice(dot + 1)]) || "Texto sin formato";
}

/** "512 B", "2.1 KB", "14 MB": the rule the rest of the app uses (`formatSize`). */
export function humanSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB"];
  let n = bytes / 1024;
  let i = 0;
  while (n >= 1024 && i < units.length - 1) {
    n /= 1024;
    i++;
  }
  return `${n.toFixed(n < 10 ? 1 : 0)} ${units[i]}`;
}

/** The banner over the first 2 MiB of a bigger text file (`file/view?head=1`). */
export function headBanner(size: number): string {
  return `Mostrando los primeros 2 MiB de ${humanSize(size)} — solo lectura`;
}

export function cursorLabel(line: number, col: number, selected: number): string {
  return `Lín. ${line}, Col. ${col}${selected ? ` (${selected} seleccionados)` : ""}`;
}

export interface StatusInput {
  line: number;
  col: number;
  selected: number;
  indent: Indent;
  utf8: boolean;
  eol: Eol;
  language: string;
  wrap: boolean;
  size: number;
}

/** The status bar's fields, in order (artboard 08): position, indentation, encoding, newlines, language, wrap, size. */
export function statusParts(s: StatusInput): string[] {
  return [
    cursorLabel(s.line, s.col, s.selected),
    indentLabel(s.indent),
    s.utf8 ? "UTF-8" : "No UTF-8",
    s.eol,
    s.language,
    `Ajuste: ${s.wrap ? "sí" : "no"}`,
    humanSize(s.size),
  ];
}

/** What a `file/view` answer needs of its shape here. */
export interface ViewAnswer {
  size: number;
  content: { kind: "text"; text: string } | { kind: "binary" } | { kind: "too_large" };
  editable?: boolean;
  truncated?: boolean;
}

/** text: edit it; readonly: not UTF-8, shown but never saved; head: the first 2 MiB of a bigger file, never saved. */
export type Body = "text" | "readonly" | "head" | "binary" | "too_large";

export function bodyKind(view: ViewAnswer): Body {
  if (view.content.kind !== "text") return view.content.kind;
  if (view.truncated) return "head";
  return view.editable === false ? "readonly" : "text";
}

/** A text file over 2 MiB answers `too_large`; asking again with `head=1` gets its first 2 MiB (binary stays too large). */
export function needsHead(view: ViewAnswer): boolean {
  return view.content.kind === "too_large" && !view.truncated;
}

export type MdMode = "code" | "split" | "preview";

/** Markdown opens rendered on phones and as code on desktop, until a choice is kept on this device. */
export function mdMode(stored: string | null, phone: boolean): MdMode {
  return stored === "code" || stored === "split" || stored === "preview" ? stored : phone ? "preview" : "code";
}

/** Split needs room: in a narrow centre it shows the last single mode used instead. */
export function shownMdMode(mode: MdMode, wide: boolean, last: "code" | "preview"): MdMode {
  return mode === "split" && !wide ? last : mode;
}

/** Monospace columns of one character code: 0 for combining marks and a pair's low half, 2 for wide CJK and astral. */
function charWidth(code: number): number {
  if (code < 0x0300) return 1;
  if (code <= 0x036f) return 0;
  if (code >= 0xdc00 && code <= 0xdfff) return 0;
  if (code >= 0xd800 && code <= 0xdbff) return 2;
  if (
    (code >= 0x1100 && code <= 0x115f) ||
    (code >= 0x2e80 && code <= 0xa4cf) ||
    (code >= 0xac00 && code <= 0xd7a3) ||
    (code >= 0xf900 && code <= 0xfaff) ||
    (code >= 0xfe30 && code <= 0xfe4f) ||
    (code >= 0xff00 && code <= 0xff60) ||
    (code >= 0xffe0 && code <= 0xffe6)
  )
    return 2;
  return 1;
}

/** Columns that `text[from..to)` takes from column `start`: tabs to the next stop. */
export function visualColumns(text: string, from: number, to: number, tabSize: number, start = 0): number {
  let c = start;
  for (let i = from; i < to; i++) {
    const code = text.charCodeAt(i);
    c += code === 9 ? tabSize - (c % tabSize) : charWidth(code);
  }
  return c - start;
}

/** Rows that the line `text[start..end)` takes in a wrapped textarea whose rows hold `cols` columns. */
export function lineRows(text: string, start: number, end: number, cols: number, tabSize: number): number {
  // Two columns per character at most, unless tabs: such a line always fits.
  if (cols < 1 || (end - start) * Math.max(2, tabSize) <= cols) return 1;
  let r = 1;
  let c = 0;
  for (let k = start; k < end; k++) {
    const code = text.charCodeAt(k);
    let w = code === 9 ? tabSize - (c % tabSize) : charWidth(code);
    if (c + w > cols && c > 0) {
      r++;
      c = 0;
      if (code === 9) w = tabSize;
    }
    c += w;
  }
  return r;
}

/**
 * Rows each line takes when the textarea wraps it (`white-space: break-spaces; line-break: anywhere`): a monospace
 * row holds `cols` columns. Approximate for fonts whose wide glyphs are not exactly two columns.
 */
export function wrapRows(text: string, starts: readonly number[], cols: number, tabSize: number): Int32Array {
  const rows = new Int32Array(starts.length);
  for (let i = 0; i < starts.length; i++) {
    rows[i] = lineRows(text, starts[i], i + 1 < starts.length ? starts[i + 1] - 1 : text.length, cols, tabSize);
  }
  return rows;
}

/**
 * The lines an edit touched, from the line starts before and after it and the change in length: old lines
 * `[from, oldTo)` became new lines `[from, newTo)`. Lines before keep their starts, lines after shift by `delta`.
 */
export function changedLines(old: readonly number[], neu: readonly number[], delta: number): { from: number; oldTo: number; newTo: number } {
  const min = Math.min(old.length, neu.length);
  let p = 0;
  while (p < min && old[p] === neu[p]) p++;
  const from = Math.max(0, p - 1);
  let s = 0;
  while (old.length - 1 - s > from && neu.length - 1 - s > from && old[old.length - 1 - s] + delta === neu[neu.length - 1 - s]) s++;
  return { from, oldTo: old.length - s, newTo: neu.length - s };
}

// Status bar languages Shiki has no grammar for (`highlight.ts` `languageFor` answers "text"): edited without colours,
// and without downloading Shiki. `tests/highlight.test.ts` checks the two lists agree.
const UNCOLOURED = new Set(["Texto sin formato", "Lock", "Propiedades", "EditorConfig"]);

/** The editor colours a file when the status bar names a language for it that Shiki has a grammar for (an SVG reads
 * as XML here, but Shiki knows no `svg`; `.env` reads as Properties, but Shiki colours it as a shell script). */
export function colourable(path: string): boolean {
  const name = path.slice(path.lastIndexOf("/") + 1).toLowerCase();
  return name === ".env" || (!UNCOLOURED.has(languageName(name)) && !name.endsWith(".svg"));
}

/** Above this many characters the editor is plain text (measured: phase 18 T5 Log). */
export const COLOUR_LIMIT = 400 * 1024;

export interface ColourInput {
  path: string;
  /** The text's length now (a paste can take it over the limit). */
  length: number;
  /** An IME is composing (`compositionstart` … `compositionend`). */
  composing: boolean;
  /** A touch screen: its selection handles, magnifier and keyboard read the textarea's own text. */
  coarse: boolean;
  focused: boolean;
  /** The textarea's height disagrees with the rows the overlay counted (a glyph that changes a row's height). */
  drift: boolean;
}

/**
 * Whether the editor keeps syntax colours for this text (`load`), whether it draws them now in place of the textarea's
 * own text (`show`), and the status bar's one-line reason when it does not. The textarea always holds the text; the
 * coloured layer behind it is only a picture of it, hidden whenever the textarea's own text must be seen.
 */
export function colourPlan(s: ColourInput): { load: boolean; show: boolean; note: string | null } {
  if (!colourable(s.path)) return { load: false, show: false, note: null };
  if (s.length > COLOUR_LIMIT) return { load: false, show: false, note: "Texto sin formato: archivo demasiado grande para los colores" };
  if (s.drift) return { load: true, show: false, note: "Texto sin formato: colores desactivados, el diseño de líneas no coincide" };
  return { load: true, show: !s.composing && !(s.coarse && s.focused), note: null };
}

/** A counter that tells the answer to the newest request from the stale ones (the editor loads Shiki asynchronously:
 * an answer for a request that a newer one replaced, or for an editor that is gone, is dropped). */
export function latest() {
  let n = 0;
  return { next: () => ++n, current: (ticket: number) => ticket === n };
}
