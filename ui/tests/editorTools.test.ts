import { test } from "node:test";
import assert from "node:assert/strict";
import {
  bodyKind,
  changedLines,
  COLOUR_LIMIT,
  colourable,
  colourPlan,
  currentMatch,
  cursorLabel,
  detectEol,
  detectIndent,
  findAll,
  findLabel,
  headBanner,
  humanSize,
  indentLabel,
  languageName,
  lineOffset,
  lineStarts,
  mdMode,
  needsHead,
  parseGoto,
  position,
  shownMdMode,
  statusParts,
  stepMatch,
  visualColumns,
  wrapRows,
} from "../src/lib/editorTools.ts";

test("lineStarts lists the offset where every line begins, one per line even when the text ends in a newline", () => {
  assert.deepEqual(lineStarts(""), [0]);
  assert.deepEqual(lineStarts("a"), [0]);
  assert.deepEqual(lineStarts("ab\ncd\n"), [0, 3, 6]);
  assert.deepEqual(lineStarts("\n\n"), [0, 1, 2]);
});

test("position turns an offset into a 1-based line and column", () => {
  const text = "ab\ncd\n\nxyz";
  const starts = lineStarts(text);
  assert.deepEqual(position(starts, 0), { line: 1, col: 1 });
  assert.deepEqual(position(starts, 2), { line: 1, col: 3 }, "the end of a line is still that line");
  assert.deepEqual(position(starts, 3), { line: 2, col: 1 });
  assert.deepEqual(position(starts, 6), { line: 3, col: 1 }, "an empty line");
  assert.deepEqual(position(starts, 10), { line: 4, col: 4 }, "the end of the text");
});

test("lineOffset finds the offset of a line and column, clamped to the text", () => {
  const text = "ab\ncdef\n\nxyz";
  const starts = lineStarts(text);
  assert.equal(lineOffset(text, starts, 1, 1), 0);
  assert.equal(lineOffset(text, starts, 2, 3), 5);
  assert.equal(lineOffset(text, starts, 2, 99), 7, "a column past the end stops at the end of the line, not on the next");
  assert.equal(lineOffset(text, starts, 3, 5), 8, "an empty line");
  assert.equal(lineOffset(text, starts, 4, 4), 12, "the last line has no newline");
  assert.equal(lineOffset(text, starts, 0, 1), 0, "below the first line is the first line");
  assert.equal(lineOffset(text, starts, 99, 1), 9, "past the last line is the last line");
  assert.equal(lineOffset(text, starts, 2, 0), 3, "column 0 is column 1");
});

test("parseGoto reads a line or line:column and says when it is out of range", () => {
  assert.equal(parseGoto("", 59), null, "nothing typed yet");
  assert.equal(parseGoto("   ", 59), null);
  assert.deepEqual(parseGoto("12", 59), { line: 12, col: null });
  assert.deepEqual(parseGoto(" 43:12 ", 59), { line: 43, col: 12 });
  assert.deepEqual(parseGoto("43,12", 59), { line: 43, col: 12 }, "a comma works like a colon");
  assert.deepEqual(parseGoto("59", 59), { line: 59, col: null }, "the last line");
  assert.deepEqual(parseGoto("60", 59), { error: "La línea 60 está fuera de rango: de 1 a 59." });
  assert.deepEqual(parseGoto("0", 59), { error: "La línea 0 está fuera de rango: de 1 a 59." });
  assert.deepEqual(parseGoto("12:0", 59), { error: "La columna 0 está fuera de rango: 1 o más." });
  assert.deepEqual(parseGoto("abc", 59), { error: "Escribe un número de línea, o línea:columna." });
  assert.deepEqual(parseGoto("1.5", 59), { error: "Escribe un número de línea, o línea:columna." });
  assert.deepEqual(parseGoto("12:", 59), { error: "Escribe un número de línea, o línea:columna." });
  assert.deepEqual(parseGoto("1", 1), { line: 1, col: null }, "a one-line file");
});

test("findAll finds every match, any case by default, and none for an empty query", () => {
  const text = "Pair pair PAIR repair";
  assert.deepEqual(findAll(text, "pair", { caseSensitive: false, wholeWord: false }), [0, 5, 10, 17]);
  assert.deepEqual(findAll(text, "pair", { caseSensitive: true, wholeWord: false }), [5, 17]);
  assert.deepEqual(findAll(text, "", { caseSensitive: false, wholeWord: false }), []);
  assert.deepEqual(findAll("a.b a+b", ".", { caseSensitive: true, wholeWord: false }), [1], "the query is literal text, not a pattern");
  assert.deepEqual(findAll("aaaa", "aa", { caseSensitive: true, wholeWord: false }), [0, 2], "matches never overlap");
});

test("findAll with whole word skips matches inside a longer word, accents and digits included", () => {
  const opts = { caseSensitive: false, wholeWord: true };
  assert.deepEqual(findAll("pair repair pair_x pair", "pair", opts), [0, 19]);
  assert.deepEqual(findAll("año añoso año", "año", opts), [0, 10]);
  assert.deepEqual(findAll("x1 x x2", "x", opts), [3]);
  assert.deepEqual(findAll("(qr) qr.ts", "qr", opts), [1, 5], "punctuation ends a word");
});

test("findAll stops at its limit, so a 2 MiB file never builds an unbounded list", () => {
  const found = findAll("a".repeat(50), "a", { caseSensitive: true, wholeWord: false }, 10);
  assert.equal(found.length, 10);
  assert.equal(findLabel(0, found.length, 10, "a"), "1 de 10+");
});

test("findLabel says n of m, No results, or nothing before a query", () => {
  assert.equal(findLabel(-1, 0, 20000, ""), "");
  assert.equal(findLabel(-1, 0, 20000, "x"), "Sin resultados");
  assert.equal(findLabel(5, 8, 20000, "x"), "6 de 8");
  assert.equal(findLabel(-1, 8, 20000, "x"), "8 encontrados");
});

test("stepMatch moves to the next or previous match and wraps around", () => {
  assert.equal(stepMatch(0, 3, false), 1);
  assert.equal(stepMatch(2, 3, false), 0, "after the last comes the first");
  assert.equal(stepMatch(0, 3, true), 2, "before the first comes the last");
  assert.equal(stepMatch(-1, 3, false), 0);
  assert.equal(stepMatch(-1, 3, true), 2);
  assert.equal(stepMatch(0, 0, false), -1, "no matches, no current one");
});

test("currentMatch is the match at or after the caret, wrapping to the first, so it survives edits", () => {
  const opts = { caseSensitive: true, wholeWord: false };
  let text = "ab x ab x ab";
  let found = findAll(text, "ab", opts);
  assert.equal(currentMatch(found, 5), 1, "the caret on the second match");
  assert.equal(currentMatch(found, 6), 2, "inside the second, the next one");
  assert.equal(currentMatch(found, 11), 0, "past the last wraps to the first");
  assert.equal(currentMatch([], 3), -1);
  // Typing before the matches moves them; the caret moves with the edit, so the same match stays current.
  text = `zz${text}`;
  found = findAll(text, "ab", opts);
  assert.equal(currentMatch(found, 5 + 2), 1);
  // Deleting the current match makes the next one current.
  text = "ab x  x ab";
  found = findAll(text, "ab", opts);
  assert.equal(currentMatch(found, 5), 1);
});

test("detectEol follows the file's own rule: CRLF only when most of its newlines are CRLF (as forSave)", () => {
  assert.equal(detectEol(""), "LF");
  assert.equal(detectEol("a\nb\n"), "LF");
  assert.equal(detectEol("a\r\nb\r\n"), "CRLF");
  assert.equal(detectEol("a\r\nb\nc\n"), "LF", "a stray CRLF in an LF file");
  assert.equal(detectEol("a\r\nb\r\nc\n"), "CRLF");
});

test("detectIndent finds tabs or the space step the file uses, and defaults to 4 spaces", () => {
  assert.deepEqual(detectIndent("a\nb\n"), { tabs: false, size: 4 });
  assert.deepEqual(detectIndent("a {\n  b {\n    c\n  }\n}\n"), { tabs: false, size: 2 });
  assert.deepEqual(detectIndent("fn x() {\n    if y {\n        z\n    }\n}\n"), { tabs: false, size: 4 });
  assert.deepEqual(detectIndent("x\n\ty\n\t\tz\n"), { tabs: true, size: 4 });
  assert.deepEqual(detectIndent("/**\n * doc\n */\nx {\n  y\n}\n"), { tabs: false, size: 2 }, "a doc comment's single space is not the step");
  assert.equal(indentLabel({ tabs: false, size: 2 }), "Espacios: 2");
  assert.equal(indentLabel({ tabs: true, size: 4 }), "Tabulación: 4");
});

test("languageName names the language from the file name", () => {
  assert.equal(languageName("ui/src/lib/pairing.ts"), "TypeScript");
  assert.equal(languageName("a/App.svelte"), "Svelte");
  assert.equal(languageName("crates/hydrod/src/lib.rs"), "Rust");
  assert.equal(languageName("docs/README.md"), "Markdown");
  assert.equal(languageName("import/clientes-2019.CSV"), "CSV");
  assert.equal(languageName("Dockerfile"), "Dockerfile");
  assert.equal(languageName("Cargo.lock"), "TOML");
  assert.equal(languageName(".gitignore"), "Ignore");
  assert.equal(languageName("notes"), "Texto sin formato");
  assert.equal(languageName("x.unknownext"), "Texto sin formato");
});

test("humanSize and headBanner describe sizes the way the rest of the app does", () => {
  assert.equal(humanSize(512), "512 B");
  assert.equal(humanSize(2150), "2.1 KB");
  assert.equal(humanSize(18 * 1024), "18 KB");
  assert.equal(humanSize(14 * 1024 * 1024), "14 MB");
  assert.equal(headBanner(14 * 1024 * 1024), "Mostrando los primeros 2 MiB de 14 MB — solo lectura");
});

test("cursorLabel and statusParts build the editor status bar", () => {
  assert.equal(cursorLabel(7, 43, 0), "Lín. 7, Col. 43");
  assert.equal(cursorLabel(33, 24, 7), "Lín. 33, Col. 24 (7 seleccionados)");
  const parts = statusParts({ line: 7, col: 43, selected: 0, indent: { tabs: false, size: 2 }, utf8: true, eol: "LF", language: "TypeScript", wrap: false, size: 2150 });
  assert.deepEqual(parts, ["Lín. 7, Col. 43", "Espacios: 2", "UTF-8", "LF", "TypeScript", "Ajuste: no", "2.1 KB"]);
  const ro = statusParts({ line: 3, col: 1, selected: 0, indent: { tabs: false, size: 4 }, utf8: false, eol: "CRLF", language: "CSV", wrap: true, size: 2458 });
  assert.deepEqual(ro, ["Lín. 3, Col. 1", "Espacios: 4", "No UTF-8", "CRLF", "CSV", "Ajuste: sí", "2.4 KB"]);
});

type View = Parameters<typeof bodyKind>[0];
const text = (extra: Partial<View> = {}): View => ({ size: 10, content: { kind: "text", text: "x" }, ...extra });

test("bodyKind decides what the editor shows from a view answer, and when to ask for the first 2 MiB", () => {
  assert.equal(bodyKind(text()), "text");
  assert.equal(bodyKind(text({ editable: false })), "readonly", "not UTF-8: shown, never saved");
  assert.equal(bodyKind(text({ truncated: true, editable: false, size: 14 << 20 })), "head");
  assert.equal(bodyKind(text({ truncated: true })), "head", "a cut text is never editable, whatever else it says");
  assert.equal(bodyKind({ size: 9, content: { kind: "binary" } }), "binary");
  assert.equal(bodyKind({ size: 3 << 20, content: { kind: "too_large" } }), "too_large");
  assert.equal(needsHead({ size: 3 << 20, content: { kind: "too_large" } }), true, "the first answer for a big file");
  assert.equal(needsHead({ size: 3 << 20, content: { kind: "too_large" }, truncated: true }), false);
  assert.equal(needsHead(text()), false);
  assert.equal(needsHead({ size: 9, content: { kind: "binary" } }), false);
});

test("mdMode adds Split to Code and Preview; Split falls back to the last single mode when the centre is narrow", () => {
  assert.equal(mdMode(null, true), "preview");
  assert.equal(mdMode(null, false), "code");
  assert.equal(mdMode("split", false), "split");
  assert.equal(mdMode("junk", false), "code");
  assert.equal(shownMdMode("split", true, "preview"), "split");
  assert.equal(shownMdMode("split", false, "preview"), "preview");
  assert.equal(shownMdMode("split", false, "code"), "code");
  assert.equal(shownMdMode("code", false, "preview"), "code");
});

test("visualColumns counts monospace columns: tabs to the next stop, wide characters as two", () => {
  assert.equal(visualColumns("abc", 0, 3, 4), 3);
  assert.equal(visualColumns("\tx", 0, 2, 4), 5);
  assert.equal(visualColumns("ab\tx", 0, 3, 4), 4, "a tab after two columns fills to column 4");
  assert.equal(visualColumns("日本", 0, 2, 4), 4);
  assert.equal(visualColumns("ab\tx", 3, 4, 4, 4), 1, "counted from a known start column");
});

test("wrapRows counts the rows each line takes when long lines wrap at the column limit", () => {
  const text = "abcd\nabcdefghij\n\n\tab";
  const starts = lineStarts(text);
  assert.deepEqual(Array.from(wrapRows(text, starts, 4, 4)), [1, 3, 1, 2]);
  assert.deepEqual(Array.from(wrapRows(text, starts, 0, 4)), [1, 1, 1, 1], "no width yet: one row each");
});

test("changedLines finds the lines an edit touched, so a wrapped 2 MiB file re-measures only those", () => {
  const a = lineStarts("ab\ncd\nef\ngh");
  assert.deepEqual(changedLines(a, lineStarts("ab\ncXd\nef\ngh"), 1), { from: 1, oldTo: 2, newTo: 2 }, "typed in line 2");
  assert.deepEqual(changedLines(a, lineStarts("ab\nc\nd\nef\ngh"), 1), { from: 1, oldTo: 2, newTo: 3 }, "a newline typed in line 2");
  assert.deepEqual(changedLines(a, lineStarts("ab\ncdef\ngh"), -1), { from: 1, oldTo: 3, newTo: 2 }, "two lines joined");
  assert.deepEqual(changedLines(a, lineStarts("aXb\ncd\nef\ngh"), 1), { from: 0, oldTo: 1, newTo: 1 }, "the first line");
  assert.deepEqual(changedLines(a, lineStarts("ab\ncd\nef\nghX"), 1), { from: 3, oldTo: 4, newTo: 4 }, "the last line");
  assert.deepEqual(changedLines(a, a, 0), { from: 3, oldTo: 4, newTo: 4 }, "same length: the caller adds the caret's line");
});


test("colourPlan colours a file in a known language up to COLOUR_LIMIT and says why a bigger one is plain", () => {
  const base = { path: "src/a.ts", composing: false, coarse: false, focused: true, drift: false };
  assert.deepEqual(colourPlan({ ...base, length: COLOUR_LIMIT }), { load: true, show: true, note: null });
  assert.deepEqual(colourPlan({ ...base, length: COLOUR_LIMIT + 1 }), { load: false, show: false, note: "Texto sin formato: archivo demasiado grande para los colores" });
  assert.deepEqual(colourPlan({ ...base, path: "notes.txt", length: 10 }), { load: false, show: false, note: null }, "no language: no note either");
  assert.deepEqual(colourPlan({ ...base, path: "big.txt", length: COLOUR_LIMIT * 4 }), { load: false, show: false, note: null });
});

test("colourPlan shows the textarea's own text while an IME composes, and on touch while the field has focus", () => {
  const base = { path: "a.rs", length: 100, composing: false, coarse: false, focused: true, drift: false };
  assert.deepEqual(colourPlan({ ...base, composing: true }), { load: true, show: false, note: null }, "composed text is never invisible");
  assert.deepEqual(colourPlan({ ...base, coarse: true, focused: true }), { load: true, show: false, note: null }, "touch: handles, magnifier and keyboard see real text");
  assert.deepEqual(colourPlan({ ...base, coarse: true, focused: false }), { load: true, show: true, note: null }, "touch: colours while reading");
  assert.deepEqual(colourPlan({ ...base, drift: true }), { load: true, show: false, note: "Texto sin formato: colores desactivados, el diseño de líneas no coincide" });
});

test("colourable is true only where the status bar names a language", () => {
  assert.equal(colourable("ui/src/App.svelte"), true);
  assert.equal(colourable("crates/hydrod/src/lib.rs"), true);
  assert.equal(colourable("notes.txt"), false);
  assert.equal(colourable("data.unknownext"), false);
  assert.equal(colourable("LICENSE"), false);
});
