import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  CLASSES,
  editRange,
  highlightLines,
  languageFor,
  LineColours,
  MAX_LINE,
  mergeSpans,
  shikiTokenizer,
  TRIES,
  type Tokenizer,
} from "../src/lib/highlight.ts";
import { colourable, latest } from "../src/lib/editorTools.ts";

const K = CLASSES.indexOf("kw");
const C = CLASSES.indexOf("cm");

/** A toy grammar: `if` is a keyword, `/* … *\/` a comment that may span lines (the state is "c" inside one). */
function toy(): Tokenizer<string> & { calls: number; refuse: number } {
  return {
    calls: 0,
    refuse: 0,
    line(text: string, state: string | null) {
      if (this.refuse > 0) {
        this.refuse--;
        return null;
      }
      this.calls++;
      let inside = state === "c";
      const raw: number[] = [];
      let at = 0;
      while (at < text.length) {
        if (inside) {
          const end = text.indexOf("*/", at);
          raw.push(at, C);
          if (end === -1) at = text.length;
          else {
            at = end + 2;
            inside = false;
          }
        } else if (text.startsWith("/*", at)) inside = true;
        else if (text.startsWith("if", at)) {
          raw.push(at, K);
          raw.push(at + 2, 0);
          at += 2;
        } else {
          raw.push(at, 0);
          at++;
        }
      }
      return { spans: mergeSpans(raw), state: inside ? "c" : "" };
    },
    same: (a: string | null, b: string | null) => (a ?? "") === (b ?? ""),
  };
}

const all = () => true;
/** Runs until nothing is left: a real grammar may give a slow first line up for one run (Shiki`s time limit). */
function settle<S>(c: LineColours<S>) {
  for (let i = 0; c.pending && i < 50; i++) c.run(all);
  assert.equal(c.pending, false);
}
const lines = (text: string) => text.split("\n");
const joined = (parts: { t: string; c: string }[] | null) => parts?.map((p) => p.t).join("");

test("editRange finds the changed middle of two texts, the common prefix first and a suffix that never overlaps it", () => {
  assert.deepEqual(editRange("abc", "abXc"), { start: 2, oldEnd: 2, newEnd: 3 });
  assert.deepEqual(editRange("abc", "abc"), { start: 3, oldEnd: 3, newEnd: 3 });
  assert.deepEqual(editRange("abcdef", "abef"), { start: 2, oldEnd: 4, newEnd: 2 });
  assert.deepEqual(editRange("aaa", "aa"), { start: 2, oldEnd: 3, newEnd: 2 }, "a repeated character: the prefix wins");
  assert.deepEqual(editRange("", "x\ny"), { start: 0, oldEnd: 0, newEnd: 3 });
  const big = "x".repeat(5000) + "MID" + "y".repeat(5000);
  assert.deepEqual(editRange(big, big.replace("MID", "M-D")), { start: 5001, oldEnd: 5002, newEnd: 5002 });
});

test("mergeSpans joins neighbouring tokens of the same colour class", () => {
  assert.deepEqual(mergeSpans([0, 1, 3, 1, 5, 0, 6, 2, 8, 2]), [0, 1, 5, 0, 6, 2]);
  assert.deepEqual(mergeSpans([]), []);
});

test("LineColours colours nothing before it runs, then every line against the text it was given", () => {
  const text = "if x\n/* a\nb */ if";
  const c = new LineColours(toy(), text);
  assert.equal(c.parts(0, "if x"), null, "plain until the tokenizer ran");
  assert.equal(c.pending, true);
  c.run(all);
  assert.equal(c.pending, false);
  assert.deepEqual(c.parts(0, "if x"), [{ t: "if", c: "kw" }, { t: " x", c: "" }]);
  assert.deepEqual(c.parts(1, "/* a"), [{ t: "/* a", c: "cm" }]);
  assert.deepEqual(c.parts(2, "b */ if"), [{ t: "b */", c: "cm" }, { t: " ", c: "" }, { t: "if", c: "kw" }]);
});

test("an edit re-tokenizes only the changed lines while the grammar state stays the same", () => {
  const tok = toy();
  const text = Array.from({ length: 100 }, (_, i) => `if ${i}`).join("\n");
  const c = new LineColours(tok, text);
  c.run(all);
  tok.calls = 0;
  c.setText(text.replace("if 50", "if 5x0"));
  c.run(all);
  assert.equal(tok.calls, 1, "one line changed, the next line's state converged at once");
  assert.deepEqual(c.parts(50, "if 5x0"), [{ t: "if", c: "kw" }, { t: " 5x0", c: "" }]);
  assert.deepEqual(c.parts(51, "if 51"), [{ t: "if", c: "kw" }, { t: " 51", c: "" }]);
});

test("an edit that changes the grammar state carries on until the state converges again", () => {
  const tok = toy();
  const text = ["if 0", "if 1", "if 2 */", "if 3", "if 4"].join("\n");
  const c = new LineColours(tok, text);
  c.run(all);
  tok.calls = 0;
  const neu = text.replace("if 0", "/* 0");
  c.setText(neu);
  c.run(all);
  assert.equal(tok.calls, 3, "lines 0-2 are re-tokenized; line 3 starts outside the comment again, so it converges");
  assert.deepEqual(c.parts(1, "if 1"), [{ t: "if 1", c: "cm" }]);
  assert.deepEqual(c.parts(3, "if 3"), [{ t: "if", c: "kw" }, { t: " 3", c: "" }]);
});

test("lines added or removed by an edit keep the colours of the lines after them in place", () => {
  const tok = toy();
  const c = new LineColours(tok, "if a\nx\nif b");
  c.run(all);
  c.setText("if a\nnew\nmore\nx\nif b");
  assert.equal(c.parts(1, "new"), null);
  assert.deepEqual(c.parts(4, "if b"), [{ t: "if", c: "kw" }, { t: " b", c: "" }], "old colours, shifted with their line");
  c.run(all);
  assert.deepEqual(c.parts(2, "more"), [{ t: "more", c: "" }]);
  c.setText("if b");
  c.run(all);
  assert.deepEqual(c.parts(0, "if b"), [{ t: "if", c: "kw" }, { t: " b", c: "" }]);
  assert.equal(c.lineCount, 1);
});

test("a replacement of hundreds of thousands of lines (a reload, a huge paste) is taken like any other edit", () => {
  const c = new LineColours(toy(), "if a");
  c.run(all);
  const many = "\n".repeat(300_000) + "if z";
  c.setText(many);
  assert.equal(c.lineCount, 300_001);
  c.run(all);
  assert.deepEqual(c.parts(300_000, "if z"), [{ t: "if", c: "kw" }, { t: " z", c: "" }]);
  c.setText("if a");
  assert.equal(c.lineCount, 1);
});

test("colours are only ever handed out for the exact current text of a line (never old text under the caret)", () => {
  const c = new LineColours(toy(), "if a\nif b");
  c.run(all);
  c.setText("if a\nif bc");
  assert.equal(c.parts(1, "if bc"), null, "the edited line is plain until re-coloured");
  assert.equal(c.parts(1, "if b"), null, "and the old text is no longer known either");
  assert.equal(c.parts(0, "if A"), null, "a caller holding other text gets nothing");
  c.run(all);
  assert.equal(joined(c.parts(1, "if bc")), "if bc");
});

test("run stops when the budget says so and the next run carries on where it stopped", () => {
  const tok = toy();
  const c = new LineColours(tok, Array.from({ length: 10 }, () => "if").join("\n"));
  let n = 0;
  assert.deepEqual(c.run(() => n++ < 3), { from: 0, to: 3 }, "the lines that got colours");
  assert.equal(tok.calls, 3);
  assert.equal(c.pending, true);
  assert.equal(c.parts(3, "if"), null);
  assert.deepEqual(c.run(all), { from: 3, to: 10 });
  assert.equal(tok.calls, 10);
  assert.equal(c.pending, false);
  assert.equal(c.run(all), null, "nothing left");
  assert.equal(c.parts(4, "if"), c.parts(4, "if"), "an unchanged line hands out the same pieces");
});

test("a line the tokenizer could not finish is tried again by the next run, then left plain", () => {
  const tok = toy();
  const c = new LineColours(tok, "if\nif");
  tok.refuse = 1;
  c.run(all);
  assert.equal(c.parts(0, "if"), null, "refused once: nothing yet");
  c.run(all);
  assert.equal(joined(c.parts(1, "if")), "if");
  const d = new LineColours(tok, "if\nif");
  tok.refuse = TRIES;
  for (let i = 0; i < TRIES; i++) d.run(all);
  assert.deepEqual(d.parts(0, "if"), [{ t: "if", c: "" }], "given up on: plain, and the rest still coloured");
  assert.deepEqual(d.parts(1, "if"), [{ t: "if", c: "kw" }]);
});

test("latest() tells a stale async answer from the newest one", () => {
  const g = latest();
  const a = g.next();
  const b = g.next();
  assert.equal(g.current(a), false);
  assert.equal(g.current(b), true);
  g.next();
  assert.equal(g.current(b), false);
});

test("file text that looks like markup stays text: layer parts are raw strings for text nodes, highlightLines escapes", async () => {
  const evil = `<img src=x onerror="alert(1)"> &amp; <script>alert(2)</script>`;
  const c = new LineColours(await shikiTokenizer("html"), evil);
  settle(c);
  const parts = c.parts(0, evil)!;
  assert.equal(joined(parts), evil, "the parts are the line itself, to be inserted as text nodes");
  const [html] = await highlightLines(evil, "html");
  assert.equal(html.includes("<img"), false);
  assert.equal(html.includes("<script"), false);
  const text = html.replace(/<span style="color:[^"]*">|<\/span>/g, "");
  assert.equal(text, evil.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;"), "only the colour spans are markup");
  const editor = readFileSync(new URL("../src/lib/FileEditor.svelte", import.meta.url), "utf8");
  assert.equal(editor.includes("{@html"), false, "the editor renders file text only as text");
});

test("Shiki's TypeScript grammar colours keywords, strings, comments, and incremental edits match a fresh pass", async () => {
  const tok = await shikiTokenizer("typescript");
  const text = 'const a = "x"; // note\nfunction f(n: number) {\n  return `t${n}`;\n}\n/* open\nstill */ let b = 1;';
  const c = new LineColours(tok, text);
  settle(c);
  const p0 = c.parts(0, 'const a = "x"; // note')!;
  assert.equal(p0[0].t, "const");
  assert.equal(p0[0].c, "kw");
  assert.ok(p0.some((p) => p.t.includes('"x"') && p.c === "str"));
  assert.ok(p0.some((p) => p.t.includes("// note") && p.c === "cm"));
  const edits = [
    (t: string) => t.replace("/* open", "// open"),
    (t: string) => t.replace("return", "return /*"),
    (t: string) => t.replace("function f", "x\ny\nfunction f"),
    (t: string) => t.replace("x\ny\n", ""),
  ];
  let now = text;
  for (const edit of edits) {
    now = edit(now);
    c.setText(now);
    settle(c);
    const fresh = new LineColours(tok, now);
    settle(fresh);
    lines(now).forEach((l, i) => assert.deepEqual(c.parts(i, l), fresh.parts(i, l), `line ${i} after editing to ${JSON.stringify(now)}`));
  }
});

test("a line longer than MAX_LINE is left plain and keeps the grammar state it started with", async () => {
  const tok = await shikiTokenizer("typescript");
  const long = "const x = " + "1 + ".repeat(MAX_LINE);
  const c = new LineColours(tok, `/* a\n${long}\nb */ const y = 2;`);
  settle(c);
  const plain = c.parts(1, long);
  assert.ok(plain?.length === 1 && plain[0].t === long && plain[0].c === "", "one plain part");
  assert.equal(c.parts(2, "b */ const y = 2;")![0].c, "cm", "still inside the comment after the long line");
});

test("the editor asks Shiki for colours exactly when the status bar names a language Shiki has", () => {
  const paths = ["a.ts", "a.tsx", "a.js", "a.mjs", "a.svelte", "a.vue", "a.rs", "a.py", "a.go", "a.java", "a.kt", "a.cs", "a.c",
    "a.h", "a.hpp", "a.cc", "a.htm", ".dockerignore", "LICENSE", "a.cpp", "a.swift", "a.rb", "a.php", "a.lua", "README.md", "a.json", "a.jsonc", "Cargo.toml", "a.yaml", "a.yml", "a.xml",
    "a.html", "a.css", "a.scss", "a.sql", "a.csv", "a.sh", "a.ps1", "a.bat", "a.cmd", "a.ini", "a.conf", "notes.txt", "x.log",
    "icon.svg", "yarn.lock", "Dockerfile", "Makefile", "Cargo.lock", ".gitignore", ".env", ".editorconfig", "a.unknownext", "noext"];
  for (const p of paths) assert.equal(colourable(p), languageFor(p) !== "text", p);
});
