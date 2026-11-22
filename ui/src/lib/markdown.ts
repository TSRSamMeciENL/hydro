// The Markdown preview of the file viewer (phase 13, S7): a small renderer for READMEs and docs, loaded only when a
// Markdown file is shown. Repository content is untrusted, so the output is built from escaped text only: raw HTML
// shows as text, every attribute value is escaped, and links and images keep only safe URLs.

/** Escapes text for element content and quoted attribute values alike. */
export function esc(s: string): string {
  return s.replace(/[&<>"']/g, (ch) => ENTITIES[ch]);
}

const ENTITIES: Record<string, string> = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };

/** Where a link goes: out of the app, to another file of the project, or to a heading of this one. */
export type LinkTarget = { kind: "url"; href: string } | { kind: "file"; path: string } | { kind: "anchor"; id: string };

const LINK_SCHEMES = new Set(["http:", "https:", "mailto:"]);
const IMAGE_SCHEMES = new Set(["http:", "https:"]);

/** GitHub-style heading slug, prefixed so headings cannot clobber the app's own element ids. */
const slug = (text: string) => "md-" + text.trim().toLowerCase().replace(/[^\p{L}\p{N}\s_-]/gu, "").replace(/\s/g, "-");

/**
 * Resolves a link of the file at `base`. Absolute URLs keep only http(s) and mailto (images: http(s)); anything else
 * with a scheme, protocol-relative URLs and control characters are refused (null). Relative paths resolve against
 * the file's folder, `/` from the project root, and never above it.
 */
export function linkTarget(href: string, base: string, image = false): LinkTarget | null {
  const raw = href.trim();
  if (!raw || /[\u0000-\u001f\u007f]/.test(raw) || raw.startsWith("//") || raw.startsWith("\\")) return null;
  // Only text starting with a scheme can parse as an absolute URL; the rest is a path of the project.
  if (/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(raw)) {
    try {
      const url = new URL(raw);
      return (image ? IMAGE_SCHEMES : LINK_SCHEMES).has(url.protocol) ? { kind: "url", href: raw.replace(/ /g, "%20") } : null;
    } catch {
      return null;
    }
  }
  if (image || raw.includes(":")) return null;
  if (raw.startsWith("#")) return { kind: "anchor", id: slug(decode(raw.slice(1))) };
  const rel = raw.replace(/[?#].*$/, "");
  const parts = rel.startsWith("/") ? [] : base.split("/").slice(0, -1);
  for (const segment of rel.split("/")) {
    // Checked after decoding too: `%3A`, `%5C`, `%00`, `%2F` or `%2E%2E` never sneak into the path.
    const part = decode(segment);
    if (/[:\\/\u0000-\u001f\u007f]/.test(part) || ((part === "." || part === "..") && part !== segment)) return null;
    if (part === "" || part === ".") continue;
    if (part === "..") {
      if (!parts.length) return null;
      parts.pop();
    } else parts.push(part);
  }
  return parts.length ? { kind: "file", path: parts.join("/") } : null;
}

function decode(s: string): string {
  try {
    return decodeURIComponent(s);
  } catch {
    return s;
  }
}

interface Ctx {
  base: string;
  /** Heading slugs used so far, to number repeats like GitHub does. */
  ids: Map<string, number>;
  /** Quotes, list items, links and emphasis open around the text being rendered. */
  depth: number;
}

/** Deeper nesting is shown as plain text, so a crafted file cannot exhaust the stack. */
const MAX_DEPTH = 32;

function nested<T>(ctx: Ctx, render: () => T): T {
  ctx.depth++;
  try {
    return render();
  } finally {
    ctx.depth--;
  }
}

/** Renders `src`, the Markdown file at `path` in its project, to HTML made only of escaped text and known tags. */
export function renderMarkdown(src: string, path = ""): string {
  const lines = src.replace(/\r\n?/g, "\n").split("\n").map((l) => l.replace(/^\t+/, (t) => "    ".repeat(t.length)));
  return blocks(lines, { base: path, ids: new Map(), depth: 0 });
}

const FENCE = /^( {0,3})(`{3,}|~{3,})(.*)$/;
const HR = /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/;
const QUOTE = /^ {0,3}> ?/;
const LIST = /^( {0,3})([-*+]|(\d{1,9})([.)]))(?:( +)(.*))?$/;

// Headings and table delimiters are checked with plain string scans: backtracking regexes went quadratic on long
// runs of spaces.

/** `# Title ##`: its level and text without the closing hashes, or null. */
function heading(line: string): { level: number; text: string } | null {
  let k = 0;
  while (k < 3 && line[k] === " ") k++;
  let level = 0;
  while (line[k + level] === "#") level++;
  const rest = line.slice(k + level);
  if (level < 1 || level > 6 || (rest && rest[0] !== " " && rest[0] !== "\t")) return null;
  const blank = (ch: string | undefined) => ch === " " || ch === "\t";
  let a = 0;
  let e = rest.length;
  while (a < e && blank(rest[a])) a++;
  while (e > a && blank(rest[e - 1])) e--;
  let h = e;
  while (h > a && rest[h - 1] === "#") h--;
  if (h === a) e = a;
  else if (h < e && blank(rest[h - 1])) {
    e = h;
    while (e > a && blank(rest[e - 1])) e--;
  }
  return { level, text: rest.slice(a, e) };
}

/** `| :--- | ---: |`: a table's delimiter row. */
function isDelimiter(line: string): boolean {
  let row = line.trim();
  if (row.startsWith("|")) row = row.slice(1);
  if (row.endsWith("|")) row = row.slice(0, -1);
  return row.split("|").every((cell) => /^:?-+:?$/.test(cell.trim()));
}

const isFence = (line: string) => {
  const m = FENCE.exec(line);
  return !!m && !(m[2][0] === "`" && m[3].includes("`"));
};

function isTable(lines: string[], i: number): boolean {
  return lines[i].includes("|") && i + 1 < lines.length && isDelimiter(lines[i + 1]) && cells(lines[i]).length === cells(lines[i + 1]).length;
}

/** Whether line `i` starts a block that ends a paragraph. */
function interrupts(lines: string[], i: number): boolean {
  const line = lines[i];
  if (isFence(line) || heading(line) || HR.test(line) || QUOTE.test(line) || isTable(lines, i)) return true;
  const m = LIST.exec(line);
  return !!m && !!m[6]?.trim() && (!m[3] || m[3] === "1");
}

function blocks(lines: string[], ctx: Ctx, tight = false): string {
  if (ctx.depth > MAX_DEPTH) return `<p>${esc(lines.join("\n").trim())}</p>`;
  const out: string[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) {
      i++;
      continue;
    }
    let h: { level: number; text: string } | null;
    if (isFence(line)) {
      const [, indent, fence] = FENCE.exec(line)!;
      const close = new RegExp(`^ {0,3}${fence[0] === "`" ? "`" : "~"}{${fence.length},}[ \\t]*$`);
      const body: string[] = [];
      for (i++; i < lines.length && !close.test(lines[i]); i++) body.push(lines[i].replace(new RegExp(`^ {0,${indent.length}}`), ""));
      i++;
      out.push(`<pre><code>${esc(body.join("\n"))}</code></pre>`);
    } else if ((h = heading(line))) {
      const { level, text } = h;
      out.push(`<h${level} id="${esc(headingId(text, ctx))}">${inline(text, ctx)}</h${level}>`);
      i++;
    } else if (HR.test(line)) {
      out.push("<hr>");
      i++;
    } else if (QUOTE.test(line)) {
      const inner: string[] = [];
      // Lines without `>` continue the quote's paragraph (lazy continuation).
      while (i < lines.length && (QUOTE.test(lines[i]) || (lines[i].trim() && inner.at(-1)?.trim() && !interrupts(lines, i)))) {
        inner.push(lines[i].replace(QUOTE, ""));
        i++;
      }
      out.push(`<blockquote>\n${nested(ctx, () => blocks(inner, ctx))}\n</blockquote>`);
    } else if (LIST.test(line)) {
      i = list(lines, i, ctx, out);
    } else if (isTable(lines, i)) {
      i = table(lines, i, ctx, out);
    } else {
      const para = [line.trimStart()];
      for (i++; i < lines.length && lines[i].trim() && !interrupts(lines, i); i++) para.push(lines[i].trimStart());
      const html = inline(para.join("\n").trimEnd(), ctx);
      out.push(tight ? html : `<p>${html}</p>`);
    }
  }
  return out.join("\n");
}

function headingId(text: string, ctx: Ctx): string {
  const id = slug(plain(text));
  const n = ctx.ids.get(id);
  ctx.ids.set(id, (n ?? -1) + 1);
  return n === undefined ? id : `${id}-${n + 1}`;
}

/** Text without inline markup, for heading ids and image alt text. */
const plain = (s: string) => s.replace(/\\([!-/:-@[-`{-~])/g, "$1").replace(/[*_`~]/g, "");

/** One list from line `i`: its items, nested blocks and kind; returns the line after it. */
function list(lines: string[], i: number, ctx: Ctx, out: string[]): number {
  const first = LIST.exec(lines[i])!;
  const ordered = !!first[3];
  const marker = ordered ? first[4] : first[2];
  const sameKind = (m: RegExpExecArray | null) => !!m && (ordered ? m[4] === marker : m[2] === marker);
  const items: string[][] = [];
  let loose = false;
  while (i < lines.length) {
    const m = LIST.exec(lines[i]);
    if (!sameKind(m) || HR.test(lines[i])) break;
    const spaces = m![5]?.length ?? 1;
    const width = m![1].length + m![2].length + (spaces > 4 ? 1 : spaces);
    const item = [spaces > 4 ? " ".repeat(spaces - 1) + m![6] : (m![6] ?? "")];
    for (i++; i < lines.length; i++) {
      const line = lines[i];
      const indent = line.length - line.trimStart().length;
      if (!line.trim()) item.push("");
      else if (indent >= width) item.push(line.slice(width));
      else if (item.at(-1)?.trim() && !interrupts(lines, i) && !LIST.test(line)) item.push(line.trimStart());
      else break;
    }
    while (item.length > 1 && !item.at(-1)!.trim()) {
      item.pop();
      // A blank line before the next item of this list makes it loose.
      if (i < lines.length && sameKind(LIST.exec(lines[i]))) loose = true;
    }
    if (item.some((l, k) => !l.trim() && k > 0 && k < item.length - 1)) loose = true;
    items.push(item);
  }
  const start = ordered ? Number(first[3]) : 1;
  const tag = ordered ? "ol" : "ul";
  const lis = items.map((item) => {
    const task = /^\[([ xX])\](?: +(.*)|$)/.exec(item[0]);
    if (task) item = [task[2] ?? "", ...item.slice(1)];
    const body = nested(ctx, () => blocks(item, ctx, !loose));
    return task ? `<li class="task"><input type="checkbox" disabled${task[1] === " " ? "" : " checked"}> ${body}</li>` : `<li>${body}</li>`;
  });
  out.push(`<${tag}${start !== 1 ? ` start="${start}"` : ""}>\n${lis.join("\n")}\n</${tag}>`);
  return i;
}

/** A row's cells: split on pipes outside code spans, escaped pipes kept as text. */
function cells(row: string): string[] {
  const s = row.trim().replace(/^\|/, "");
  const out: string[] = [];
  let cell = "";
  let code = false;
  for (let k = 0; k < s.length; k++) {
    const c = s[k];
    if (c === "\\" && s[k + 1] === "|") {
      cell += "|";
      k++;
    } else if (c === "|" && !code) {
      out.push(cell);
      cell = "";
    } else {
      if (c === "`") code = !code;
      cell += c;
    }
  }
  if (cell.trim() || !s.endsWith("|")) out.push(cell);
  return out.map((c) => c.trim());
}

function table(lines: string[], i: number, ctx: Ctx, out: string[]): number {
  const head = cells(lines[i]);
  const align = cells(lines[i + 1]).map((d) => (d.startsWith(":") && d.endsWith(":") ? "al-c" : d.endsWith(":") ? "al-r" : d.startsWith(":") ? "al-l" : ""));
  const cell = (tag: string, text: string, k: number) => `<${tag}${align[k] ? ` class="${align[k]}"` : ""}>${inline(text, ctx)}</${tag}>`;
  const rows: string[] = [];
  for (i += 2; i < lines.length && lines[i].trim() && !interrupts(lines, i); i++) {
    const row = cells(lines[i]);
    rows.push(`<tr>${head.map((_, k) => cell("td", row[k] ?? "", k)).join("")}</tr>`);
  }
  const body = rows.length ? `\n<tbody>\n${rows.join("\n")}\n</tbody>` : "";
  out.push(`<div class="table"><table>\n<thead><tr>${head.map((h, k) => cell("th", h, k)).join("")}</tr></thead>${body}\n</table></div>`);
  return i;
}

const PUNCT = /[!-/:-@[-`{-~]/;
const EXTERNAL = ' target="_blank" rel="noopener noreferrer"';

function anchor(target: LinkTarget, inner: string, title: string | null): string {
  const t = title ? ` title="${esc(title)}"` : "";
  if (target.kind === "url") return `<a href="${esc(target.href)}"${t}${EXTERNAL}>${inner}</a>`;
  if (target.kind === "file") return `<a href="#" data-path="${esc(target.path)}"${t}>${inner}</a>`;
  return `<a href="#" data-anchor="${esc(target.id)}"${t}>${inner}</a>`;
}

const isSpace = (ch: string | undefined) => ch !== undefined && /\s/.test(ch);

/**
 * Lookups over one inline text, each built once on first use, so that no scan restarts from every `[`, backtick or
 * `<`: repository content is untrusted, and a single long line must not freeze the page.
 */
class Scan {
  private nexts = new Map<string, Int32Array>();
  private brackets: Int32Array | null = null;
  private parens: Int32Array | null = null;
  private escaped: Uint8Array | null = null;
  private ticks: Map<number, number[]> | null = null;

  readonly s: string;

  constructor(s: string) {
    this.s = s;
  }

  /** The first index from `from` on where `hit` holds, or the text's length. */
  next(key: string, hit: (k: number) => boolean, from: number): number {
    const n = this.s.length;
    if (from >= n) return n;
    let table = this.nexts.get(key);
    if (!table) {
      table = new Int32Array(n);
      for (let k = n - 1, at = n; k >= 0; k--) table[k] = at = hit(k) ? k : at;
      this.nexts.set(key, table);
    }
    return table[from];
  }

  /** Characters taken literally by a backslash before them. */
  isEscaped(k: number): boolean {
    if (!this.escaped) {
      const s = this.s;
      this.escaped = new Uint8Array(s.length);
      for (let j = 0; j < s.length; j++) if (s[j] === "\\" && PUNCT.test(s[j + 1] ?? "")) this.escaped[++j] = 1;
    }
    return this.escaped[k] === 1;
  }

  /** The `]` closing the `[` at `i` (a backslash skips the next character), or -1. */
  bracketClose(i: number): number {
    if (!this.brackets) {
      const s = this.s;
      const close = (this.brackets = new Int32Array(s.length).fill(-1));
      const open: number[] = [];
      for (let k = 0; k < s.length; k++) {
        if (s[k] === "\\") k++;
        else if (s[k] === "[") open.push(k);
        else if (s[k] === "]" && open.length) close[open.pop()!] = k;
      }
    }
    return this.brackets[i];
  }

  /** The `)` closing the unescaped `(` at `i` before any whitespace, or -1. */
  parenClose(i: number): number {
    if (!this.parens) {
      const s = this.s;
      const close = (this.parens = new Int32Array(s.length).fill(-1));
      let open: number[] = [];
      for (let k = 0; k < s.length; k++) {
        if (isSpace(s[k])) open = [];
        else if (this.isEscaped(k)) continue;
        else if (s[k] === "(") open.push(k);
        else if (s[k] === ")" && open.length) close[open.pop()!] = k;
      }
    }
    return this.parens[i];
  }

  /** Where the backtick run at `i` ends. */
  tickEnd(i: number): number {
    return this.next("not`", (k) => this.s[k] !== "`", i);
  }

  /** The start of the first whole backtick run of length `len` from `from` on, or -1. */
  tickClose(from: number, len: number): number {
    if (!this.ticks) {
      this.ticks = new Map();
      for (let k = 0; k < this.s.length; ) {
        if (this.s[k] !== "`") {
          k++;
          continue;
        }
        const end = this.tickEnd(k);
        const starts = this.ticks.get(end - k) ?? [];
        starts.push(k);
        this.ticks.set(end - k, starts);
        k = end;
      }
    }
    const starts = this.ticks.get(len);
    if (!starts) return -1;
    let lo = 0;
    let hi = starts.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (starts[mid] < from) lo = mid + 1;
      else hi = mid;
    }
    return lo < starts.length ? starts[lo] : -1;
  }

  /** Past the spaces and newlines from `i` on. */
  skipBlank(i: number): number {
    return this.next("blank", (k) => this.s[k] !== " " && this.s[k] !== "\n", i);
  }
}

/** `<scheme:…>` or `<user@host.tld>` at `i`: the address and where the autolink ends. */
function autolink(scan: Scan, i: number): { body: string; end: number } | null {
  const s = scan.s;
  const end = scan.next("ws<>", (k) => isSpace(s[k]) || s[k] === "<" || s[k] === ">", i + 1);
  if (s[end] !== ">") return null;
  const body = s.slice(i + 1, end);
  if (/^[a-zA-Z][a-zA-Z0-9+.-]{1,31}:/.test(body)) return { body, end: end + 1 };
  const at = body.indexOf("@");
  if (at <= 0 || body.indexOf("@", at + 1) !== -1 || body.slice(0, at).includes(":")) return null;
  const domain = body.slice(at + 1);
  const dot = domain.indexOf(".", 1);
  return dot !== -1 && dot < domain.length - 1 ? { body, end: end + 1 } : null;
}

/** Characters that may start inline markup. */
const MARKUP = new Set("\\ `![<hH*_~");

/** Characters left out at the end of a bare URL. */
const URL_TAIL = new Set(".,:;!?\"')]*_~");

/** Inline markup of a block's text; `links` is off inside a link's own text. */
function inline(s: string, ctx: Ctx, links = true): string {
  if (ctx.depth > MAX_DEPTH) return esc(s);
  const scan = new Scan(s);
  let out = "";
  let i = 0;
  // Emphasis runs already looked for in vain: none closes later either, so unmatched runs cost one scan, not one each.
  const unclosed = new Set<string>();
  while (i < s.length) {
    const c = s[i];
    let m: { body: string; end: number } | null;
    if (c === "\\" && s[i + 1] === "\n") {
      out += "<br>\n";
      i += 2;
    } else if (c === "\\" && i + 1 < s.length && PUNCT.test(s[i + 1])) {
      out += esc(s[i + 1]);
      i += 2;
    } else if (c === " ") {
      const end = scan.next("not ", (k) => s[k] !== " ", i);
      if (end - i >= 2 && s[end] === "\n") {
        out += "<br>\n";
        i = end + 1;
      } else {
        out += s.slice(i, end);
        i = end;
      }
    } else if (c === "`") {
      const end = scan.tickEnd(i);
      const len = end - i;
      const close = scan.tickClose(end, len);
      if (close === -1) {
        out += s.slice(i, end);
        i = end;
        continue;
      }
      let code = s.slice(end, close).replace(/\n/g, " ");
      if (code.length > 2 && code[0] === " " && code[code.length - 1] === " " && /[^ ]/.test(code)) code = code.slice(1, -1);
      out += `<code>${esc(code)}</code>`;
      i = close + len;
    } else if ((c === "!" && s[i + 1] === "[") || (c === "[" && links)) {
      const image = c === "!";
      const link = parseLink(scan, image ? i + 1 : i);
      if (!link) {
        out += esc(c);
        i++;
        continue;
      }
      const target = linkTarget(link.dest, ctx.base, image);
      if (image) {
        const alt = esc(plain(link.text));
        const t = link.title ? ` title="${esc(link.title)}"` : "";
        if (target?.kind === "url") out += `<img src="${esc(target.href)}" alt="${alt}"${t} loading="lazy" referrerpolicy="no-referrer">`;
        else if (alt) out += `<span class="img-alt">${alt}</span>`;
      } else {
        const text = nested(ctx, () => inline(link.text, ctx, false));
        out += target ? anchor(target, text, link.title) : text;
      }
      i = link.end;
    } else if (c === "<" && (m = autolink(scan, i))) {
      const url = m.body.includes(":") ? m.body : `mailto:${m.body}`;
      const target = links ? linkTarget(url, ctx.base) : null;
      out += target?.kind === "url" ? anchor(target, esc(m.body), null) : esc(s.slice(i, m.end));
      i = m.end;
    } else if (links && (c === "h" || c === "H") && !/[\p{L}\p{N}]/u.test(s[i - 1] ?? "") && /^https?:\/\/./i.test(s.slice(i, i + 9))) {
      let end = scan.next("ws<", (k) => isSpace(s[k]) || s[k] === "<", i);
      while (end > i && URL_TAIL.has(s[end - 1])) end--;
      const url = s.slice(i, end);
      const target = linkTarget(url, ctx.base);
      out += target?.kind === "url" ? anchor(target, esc(url), null) : esc(url);
      i = end;
    } else if (c === "*" || c === "_" || c === "~") {
      const em = emphasis(scan, i, ctx, links, unclosed);
      out += em.html;
      i = em.end;
    } else {
      // Plain text up to the next character that may start markup, escaped at once.
      const end = Math.max(i + 1, scan.next("plain", (k) => MARKUP.has(s[k]), i + 1));
      out += esc(s.slice(i, end));
      i = end;
    }
  }
  return out;
}

const space = (ch: string | undefined) => ch === undefined || /\s/.test(ch);
const word = (ch: string | undefined) => ch !== undefined && /[\p{L}\p{N}]/u.test(ch);

/** `*em*`, `**strong**`, `***both***` (or with `_`, not inside words) and `~~del~~`; otherwise the run as text. */
function emphasis(scan: Scan, i: number, ctx: Ctx, links: boolean, unclosed: Set<string>): { html: string; end: number } {
  const s = scan.s;
  const d = s[i];
  let n = 0;
  while (s[i + n] === d) n++;
  const literal = { html: esc(s.slice(i, i + n)), end: i + n };
  if ((d === "~" && n !== 2) || space(s[i + n]) || (d === "_" && word(s[i - 1]))) return literal;
  const take = Math.min(n, 3);
  const run = d.repeat(take);
  if (unclosed.has(run)) return literal;
  for (let j = i + n + 1; j <= s.length - take; j++) {
    if (s[j] === "`") {
      // Delimiters inside code spans do not close.
      const end = scan.tickEnd(j);
      const close = scan.tickClose(end, end - j);
      j = (close === -1 ? end : close + (end - j)) - 1;
      continue;
    }
    if (!s.startsWith(run, j) || s[j + take] === d || s[j - 1] === d || space(s[j - 1]) || (d === "_" && word(s[j + take]))) continue;
    const inner = nested(ctx, () => inline(s.slice(i + take, j), ctx, links));
    const lead = esc(d.repeat(n - take));
    const html = d === "~" ? `<del>${inner}</del>` : take === 1 ? `<em>${inner}</em>` : take === 2 ? `<strong>${inner}</strong>` : `<em><strong>${inner}</strong></em>`;
    return { html: lead + html, end: j + take };
  }
  unclosed.add(run);
  return literal;
}

/**
 * `[text](dest "title")` from the `[` at `i`. Brackets and parentheses are matched once per text and the scans jump
 * over them, and nothing is copied until the whole link is known to close.
 */
function parseLink(scan: Scan, i: number): { text: string; dest: string; title: string | null; end: number } | null {
  const s = scan.s;
  const k = scan.bracketClose(i);
  if (k === -1 || s[k + 1] !== "(") return null;
  const start = scan.skipBlank(k + 2);
  let destEnd: number;
  let after: number;
  if (s[start] === "<") {
    const close = scan.next(">", (x) => s[x] === ">", start + 1);
    if (close === s.length || scan.next("<\n", (x) => s[x] === "<" || s[x] === "\n", start + 1) < close) return null;
    destEnd = close;
    after = close + 1;
  } else {
    // A destination ends at whitespace or at the `)` that its own parentheses leave unmatched.
    let x = start;
    for (;;) {
      const y = scan.next("dest", (q) => isSpace(s[q]) || ((s[q] === "(" || s[q] === ")") && !scan.isEscaped(q)), x);
      if (y === s.length || s[y] !== "(") {
        destEnd = y;
        break;
      }
      const close = scan.parenClose(y);
      if (close === -1) {
        destEnd = scan.next("ws", (q) => isSpace(s[q]), y);
        break;
      }
      x = close + 1;
    }
    after = destEnd;
  }
  let titleAt = -1;
  let titleEnd = -1;
  const t = scan.skipBlank(after);
  if (t > after && (s[t] === '"' || s[t] === "'" || s[t] === "(")) {
    const quote = s[t] === "(" ? ")" : s[t];
    const close = scan.next(quote, (q) => s[q] === quote, t + 1);
    if (close < s.length) {
      titleAt = t + 1;
      titleEnd = close;
      after = close + 1;
    }
  }
  const end = scan.skipBlank(after);
  if (s[end] !== ")") return null;
  const dest = s[start] === "<" ? s.slice(start + 1, destEnd) : s.slice(start, destEnd).replace(/\\([!-/:-@[-`{-~])/g, "$1");
  return { text: s.slice(i + 1, k), dest, title: titleAt === -1 ? null : s.slice(titleAt, titleEnd), end: end + 1 };
}
