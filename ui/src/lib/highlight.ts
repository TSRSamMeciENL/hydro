// Shiki, loaded lazily by the diff view and the editor. Nothing here imports another module of the app, so the ui tests
// load it straight from Node with the real grammars.
import { bundledLanguagesInfo, createHighlighter, type BundledLanguage, type Grammar, type Highlighter } from "shiki";
import { createJavaScriptRegexEngine } from "shiki/engine/javascript";

const THEME = "github-dark-default";

let highlighter: Promise<Highlighter> | null = null;

function getHighlighter(): Promise<Highlighter> {
  // The JavaScript regex engine avoids shipping the Oniguruma WebAssembly binary.
  highlighter ??= createHighlighter({ themes: [THEME], langs: [], engine: createJavaScriptRegexEngine() });
  return highlighter;
}

const byName = new Map<string, string>();
for (const info of bundledLanguagesInfo) {
  byName.set(info.id, info.id);
  for (const alias of info.aliases ?? []) byName.set(alias, info.id);
}
const special: Record<string, string> = {
  dockerfile: "docker",
  makefile: "make",
  "cargo.lock": "toml",
  ".gitignore": "shellscript",
  ".dockerignore": "shellscript",
  ".env": "shellscript",
};
// Extensions the status bar names (editorTools `languageName`) that Shiki knows under another name.
const extensions: Record<string, string> = { h: "c", hpp: "cpp", cc: "cpp", htm: "html" };

export function languageFor(path: string): string {
  const name = path.split("/").pop()!.toLowerCase();
  if (special[name]) return special[name];
  const ext = name.includes(".") ? name.split(".").pop()! : "";
  return byName.get(ext) ?? extensions[ext] ?? "text";
}

/** `text.ts`'s `escapeHtml`, kept here so this module needs no relative import. */
const escapeHtml = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

/** Returns one HTML string per line, with tokens colored. */
// Loaded lazily by the viewer, so the terminal-only path never downloads Shiki.
export async function highlightLines(text: string, lang: string): Promise<string[]> {
  const h = await getHighlighter();
  if (lang !== "text" && !h.getLoadedLanguages().includes(lang)) {
    await h.loadLanguage(lang as BundledLanguage);
  }
  const { tokens } = h.codeToTokens(text, { lang: lang as BundledLanguage, theme: THEME });
  return tokens.map((line) =>
    line.map((t) => `<span style="color:${t.color ?? "inherit"}">${escapeHtml(t.content)}</span>`).join(""),
  );
}

// The editor's colours (design/hydro-compact 08): the file is tokenized line by line, each line from the grammar state
// the line above ended in, and kept per line. After an edit only the changed lines are tokenized again, and the lines
// after them only until a line ends in the state it ended in before (the grammar state "converges"). Colours are
// classes, never inline colours: FileEditor maps each class to a design token.

/** Colour classes; a span holds an index into this list (0 = the text's own colour). */
export const CLASSES = ["", "kw", "str", "num", "fn", "cm", "ty", "tag"] as const;

// github-dark-default's syntax colours (the theme the viewer and DiffView use) → class: keyword, string, constant,
// function, comment, type/variable, tag. Its invalid-code red counts as a keyword, its "ignored" near-black as a comment.
const THEME_CLASS: Record<string, string> = {
  "#ff7b72": "kw",
  "#ffa198": "kw",
  "#a5d6ff": "str",
  "#79c0ff": "num",
  "#d2a8ff": "fn",
  "#8b949e": "cm",
  "#161b22": "cm",
  "#ffa657": "ty",
  "#7ee787": "tag",
};

/** Longer lines are left plain (one line cannot be split across idle slices; VS Code has the same kind of limit). */
export const MAX_LINE = 1000;
/** A line that takes longer is given up for this run (Shiki's `timeLimit`) and tried again in the next one. */
const LINE_TIME = 25;
// The first lines a grammar meets in a session are slow (V8 compiles its regular expressions), so give a few tries.
export const TRIES = 8;

/** One line's colours: `[offset, class, offset, class, …]`, each class running to the next offset. */
export type Spans = number[];

export interface Tokenizer<S> {
  /** The spans of `text` and the state after it, or null when it ran out of time (the caller tries again later). */
  line(text: string, state: S | null): { spans: Spans; state: S | null } | null;
  same(a: S | null, b: S | null): boolean;
}

/** Joins neighbouring spans of the same class. */
export function mergeSpans(raw: Spans): Spans {
  const out: Spans = [];
  for (let k = 0; k < raw.length; k += 2) {
    if (out.length && out[out.length - 1] === raw[k + 1]) continue;
    out.push(raw[k], raw[k + 1]);
  }
  return out;
}

/**
 * Where two texts differ: the common prefix ends at `start`; after `oldEnd` (old text) and `newEnd` (new text) they
 * are the same to the end. The suffix never reaches back into the prefix.
 */
export function editRange(a: string, b: string): { start: number; oldEnd: number; newEnd: number } {
  const n = Math.min(a.length, b.length);
  let p = 0;
  // Whole blocks first: a keystroke in a 400 KiB file compares a few hundred blocks, not 400 000 characters.
  for (let step = 4096; step >= 1; step >>= 3) while (p + step <= n && a.startsWith(b.slice(p, p + step), p)) p += step;
  let s = 0;
  const max = n - p;
  for (let step = 4096; step >= 1; step >>= 3) while (s + step <= max && a.endsWith(b.slice(b.length - s - step, b.length - s), a.length - s)) s += step;
  return { start: p, oldEnd: a.length - s, newEnd: b.length - s };
}

/** The offset where each line of `text` begins. */
function starts(text: string): number[] {
  const out = [0];
  for (let at = text.indexOf("\n"); at !== -1; at = text.indexOf("\n", at + 1)) out.push(at + 1);
  return out;
}

/** Per-line colours of a text that is edited: `setText` after every change, `run` in idle time, `parts` to draw. */
export class LineColours<S> {
  private text: string;
  private begins: number[];
  private lines: string[];
  private spans: (Spans | null)[];
  /** The state each line was tokenized from, and the state after it. */
  private from: (S | null)[];
  private ends: (S | null)[];
  /** The pieces last handed out per line, so an unchanged line gets the same array (the editor then skips it). */
  private memo: (Part[] | null)[];
  /** First lines of the stretches still to tokenize, ascending. Every line above the first is settled. */
  private dirty: number[] = [0];
  private tries = new Map<number, number>();
  /** Bumped by every `setText`. */
  generation = 0;

  private tok: Tokenizer<S>;

  constructor(tok: Tokenizer<S>, text: string) {
    this.tok = tok;
    this.text = text;
    this.begins = starts(text);
    this.lines = this.begins.map((b, i) => text.slice(b, i + 1 < this.begins.length ? this.begins[i + 1] - 1 : text.length));
    this.spans = new Array(this.lines.length).fill(null);
    this.from = new Array(this.lines.length).fill(null);
    this.ends = new Array(this.lines.length).fill(null);
    this.memo = new Array(this.lines.length).fill(null);
  }

  get lineCount(): number {
    return this.lines.length;
  }

  /** Lines are left to tokenize. */
  get pending(): boolean {
    return this.dirty.length > 0;
  }

  /** The text changed: the changed lines lose their colours at once; the lines after keep theirs until `run`. */
  setText(neu: string) {
    if (neu === this.text) return;
    this.generation++;
    const r = editRange(this.text, neu);
    const b = this.begins;
    const at = (offset: number) => {
      let lo = 0;
      let hi = b.length - 1;
      while (lo < hi) {
        const mid = (lo + hi + 1) >> 1;
        if (b[mid] <= offset) lo = mid;
        else hi = mid - 1;
      }
      return lo;
    };
    const first = at(r.start);
    const oldTo = at(r.oldEnd) + 1;
    const added: string[] = [];
    const addedBegins: number[] = [];
    let pos = b[first];
    for (;;) {
      const nl = neu.indexOf("\n", pos);
      const end = nl === -1 ? neu.length : nl;
      added.push(neu.slice(pos, end));
      addedBegins.push(pos);
      if (nl === -1 || nl >= r.newEnd) break;
      pos = nl + 1;
    }
    const delta = neu.length - this.text.length;
    const shift = added.length - (oldTo - first);
    const after = b.slice(oldTo).map((x) => x + delta);
    this.begins = b.slice(0, first).concat(addedBegins, after);
    // Rebuilt, not spliced: a spread of hundreds of thousands of lines would overflow the call stack.
    const put = <T>(list: T[], items: T[]) => list.slice(0, first).concat(items, list.slice(oldTo));
    const nulls = new Array(added.length).fill(null);
    this.lines = put(this.lines, added);
    this.spans = put(this.spans, nulls);
    this.from = put(this.from, nulls);
    this.ends = put(this.ends, nulls);
    this.memo = put(this.memo, nulls);
    const dirty = this.dirty.filter((i) => i < first).concat(first, this.dirty.filter((i) => i >= oldTo).map((i) => i + shift));
    this.dirty = dirty.filter((i, k) => k === 0 || i > dirty[k - 1]);
    this.tries.clear();
    this.text = neu;
  }

  /** Tokenizes lines in order while `more()` allows; stops early when a line ran out of time. Answers the lines that
   * got new colours, `[from, to)`, or null. */
  run(more: () => boolean): { from: number; to: number } | null {
    const n = this.lines.length;
    let from = -1;
    let to = -1;
    while (this.dirty.length && more()) {
      const i = this.dirty[0];
      if (i >= n) {
        this.dirty.shift();
        continue;
      }
      const prev = i > 0 ? this.ends[i - 1] : null;
      let r = this.tok.line(this.lines[i], prev);
      if (!r) {
        const tried = (this.tries.get(i) ?? 0) + 1;
        if (tried < TRIES) {
          this.tries.set(i, tried);
          break;
        }
        r = { spans: [], state: prev };
      }
      this.tries.delete(i);
      this.spans[i] = r.spans;
      this.memo[i] = null;
      if (from < 0) from = i;
      to = i + 1;
      this.from[i] = prev;
      this.ends[i] = r.state;
      const j = i + 1;
      if (this.dirty[1] === j) this.dirty.shift();
      if (j < n && (this.spans[j] === null || !this.tok.same(this.from[j], r.state))) this.dirty[0] = j;
      else this.dirty.shift();
    }
    return from < 0 ? null : { from, to };
  }

  /** The coloured pieces of line `i`, or null unless it is coloured for exactly `line` (the text on screen now). */
  parts(i: number, line: string): Part[] | null {
    const s = this.spans[i];
    if (!s || this.lines[i] !== line) return null;
    return (this.memo[i] ??= pieces(line, s));
  }
}

/** A line cut at its spans: the text of each piece and its class. */
export type Part = { t: string; c: string };

function pieces(line: string, s: Spans): Part[] {
  if (!s.length) return line ? [{ t: line, c: "" }] : [];
  const out: Part[] = [];
  if (s[0] > 0) out.push({ t: line.slice(0, s[0]), c: "" });
  for (let k = 0; k < s.length; k += 2) {
    const end = k + 2 < s.length ? s[k + 2] : line.length;
    if (end > s[k]) out.push({ t: line.slice(s[k], end), c: CLASSES[s[k + 1]] ?? "" });
  }
  return out;
}

/** The grammar state between two lines (vscode-textmate's `StateStack`). */
type State = ReturnType<Grammar["tokenizeLine2"]>["ruleStack"];

/** A tokenizer for one of Shiki's languages (`languageFor`), sharing the diff view's highlighter and theme. */
export async function shikiTokenizer(lang: string): Promise<Tokenizer<State>> {
  const h = await getHighlighter();
  if (!h.getLoadedLanguages().includes(lang)) await h.loadLanguage(lang as BundledLanguage);
  const grammar = h.getLanguage(lang);
  const { colorMap } = h.setTheme(THEME);
  const classOf = colorMap.map((hex) => Math.max(0, CLASSES.indexOf((THEME_CLASS[hex.toLowerCase()] ?? "") as (typeof CLASSES)[number])));
  return {
    line(text, state) {
      if (text.length > MAX_LINE) return { spans: [], state };
      const r = grammar.tokenizeLine2(text, state, LINE_TIME);
      if (r.stoppedEarly) return null;
      const raw: Spans = [];
      // Each token is [start offset, metadata]; the foreground colour id sits in bits 15-23 of the metadata.
      for (let k = 0; k < r.tokens.length; k += 2) raw.push(r.tokens[k], classOf[(r.tokens[k + 1] & 0xff8000) >>> 15] ?? 0);
      return { spans: mergeSpans(raw), state: r.ruleStack };
    },
    same: (a, b) => a === b || (!!a && !!b && a.equals(b)),
  };
}
