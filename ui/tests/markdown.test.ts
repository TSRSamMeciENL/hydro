// The Markdown preview of the file viewer (phase 13, S7): each construct it renders and, since repository content is
// untrusted, proof that raw HTML, scripts, event handlers and unsafe URLs never reach the page.
import { test } from "node:test";
import assert from "node:assert/strict";
import { linkTarget, renderMarkdown } from "../src/lib/markdown.ts";

const md = (src: string, path = "README.md") => renderMarkdown(src, path);

/** Every tag in the output must be one the renderer writes, with only its own attributes and quoted values. */
const TAG = /^<\/?(?:h[1-6]|p|em|strong|del|code|pre|blockquote|ul|ol|li|a|img|input|hr|br|div|table|thead|tbody|tr|th|td|span)(?:\s+(?:id|class|href|title|target|rel|data-path|data-anchor|src|alt|loading|referrerpolicy|start|type|disabled|checked)(?:="[^"<>]*")?)*\s*>/;
function assertSafe(html: string) {
  for (let i = html.indexOf("<"); i !== -1; i = html.indexOf("<", i + 1)) {
    assert.match(html.slice(i), TAG, `unexpected markup at: ${html.slice(i, i + 60)}`);
  }
  assert.doesNotMatch(html, /href="(?!https?:|mailto:|#")/i, "only http(s), mailto or in-app links");
  assert.doesNotMatch(html, /src="(?!https?:)/i, "only http(s) images");
}

test("headings # to ######, with ids for in-page links and closing hashes dropped", () => {
  assert.equal(md("# Hydro"), '<h1 id="md-hydro">Hydro</h1>');
  assert.equal(md("###### Six ##"), '<h6 id="md-six">Six</h6>');
  assert.equal(md("## Set up & run\n## Set up & run"), '<h2 id="md-set-up--run">Set up &amp; run</h2>\n<h2 id="md-set-up--run-1">Set up &amp; run</h2>');
  assert.equal(md("#tag"), "<p>#tag</p>", "no space, no heading");
});

test("paragraphs split on blank lines; two trailing spaces or a backslash break the line", () => {
  assert.equal(md("one\ntwo\n\nthree"), "<p>one\ntwo</p>\n<p>three</p>");
  assert.equal(md("a  \nb\\\nc"), "<p>a<br>\nb<br>\nc</p>");
});

test("emphasis, strong, both, strikethrough and code spans", () => {
  assert.equal(md("*em* _em_ **strong** __strong__ ***both*** ~~gone~~"), "<p><em>em</em> <em>em</em> <strong>strong</strong> <strong>strong</strong> <em><strong>both</strong></em> <del>gone</del></p>");
  assert.equal(md("`a < b` and ``x ` y``"), "<p><code>a &lt; b</code> and <code>x ` y</code></p>");
  assert.equal(md("2 * 3 * 4 and snake_case_name"), "<p>2 * 3 * 4 and snake_case_name</p>", "no emphasis inside words or around spaces");
  assert.equal(md("\\*not em\\*"), "<p>*not em*</p>");
  assert.equal(md("**`code` inside**"), "<p><strong><code>code</code> inside</strong></p>");
});

test("fenced code blocks keep their text verbatim, escaped, with ``` or ~~~", () => {
  assert.equal(md("```ts\nif (a < b) {\n  **x**\n}\n```"), "<pre><code>if (a &lt; b) {\n  **x**\n}</code></pre>");
  assert.equal(md("~~~\n# not a heading\n~~~\nafter"), "<pre><code># not a heading</code></pre>\n<p>after</p>");
  assert.equal(md("```\nopen to the end"), "<pre><code>open to the end</code></pre>");
});

test("block quotes nest other blocks", () => {
  assert.equal(md("> quoted\n> text\n>\n> - item"), "<blockquote>\n<p>quoted\ntext</p>\n<ul>\n<li>item</li>\n</ul>\n</blockquote>");
  assert.equal(md("> > deep"), "<blockquote>\n<blockquote>\n<p>deep</p>\n</blockquote>\n</blockquote>");
});

test("unordered, ordered (with their start) and nested lists", () => {
  assert.equal(md("- a\n* b\n+ c"), "<ul>\n<li>a</li>\n</ul>\n<ul>\n<li>b</li>\n</ul>\n<ul>\n<li>c</li>\n</ul>");
  assert.equal(md("- a\n- b **bold**"), "<ul>\n<li>a</li>\n<li>b <strong>bold</strong></li>\n</ul>");
  assert.equal(md("1. one\n2. two"), "<ol>\n<li>one</li>\n<li>two</li>\n</ol>");
  assert.equal(md("3) three\n4) four"), '<ol start="3">\n<li>three</li>\n<li>four</li>\n</ol>');
  assert.equal(md("- a\n  - b\n    1. c\n- d"), "<ul>\n<li>a\n<ul>\n<li>b\n<ol>\n<li>c</li>\n</ol></li>\n</ul></li>\n<li>d</li>\n</ul>");
  assert.equal(md("- a\n\n- b"), "<ul>\n<li><p>a</p></li>\n<li><p>b</p></li>\n</ul>", "a blank line between items makes them paragraphs");
  assert.equal(md("- a\ncontinued"), "<ul>\n<li>a\ncontinued</li>\n</ul>");
});

test("task lists show read-only checkboxes", () => {
  assert.equal(md("- [ ] todo\n- [x] done\n- [X] also"), '<ul>\n<li class="task"><input type="checkbox" disabled> todo</li>\n<li class="task"><input type="checkbox" disabled checked> done</li>\n<li class="task"><input type="checkbox" disabled checked> also</li>\n</ul>');
});

test("links: http(s) and mailto open outside, with their title", () => {
  assert.equal(md('[site](https://example.com/a?b=1&c=2 "The site")'), '<p><a href="https://example.com/a?b=1&amp;c=2" title="The site" target="_blank" rel="noopener noreferrer">site</a></p>');
  assert.equal(md("[mail](mailto:dev@example.com)"), '<p><a href="mailto:dev@example.com" target="_blank" rel="noopener noreferrer">mail</a></p>');
  assert.equal(md("<https://example.com> and https://example.com/x."), '<p><a href="https://example.com" target="_blank" rel="noopener noreferrer">https://example.com</a> and <a href="https://example.com/x" target="_blank" rel="noopener noreferrer">https://example.com/x</a>.</p>');
});

test("relative links open that file of the project in the viewer; #links jump to a heading", () => {
  assert.equal(md("[api](../api.md#top)", "docs/guide/README.md"), '<p><a href="#" data-path="docs/api.md">api</a></p>');
  assert.equal(md("[root](/LICENSE)", "docs/README.md"), '<p><a href="#" data-path="LICENSE">root</a></p>');
  assert.equal(md("[sp](./my%20file.md)", "README.md"), '<p><a href="#" data-path="my file.md">sp</a></p>');
  assert.equal(md("[up](../../x.md)", "docs/README.md"), "<p>up</p>", "nothing above the project root");
  assert.equal(md("[usage](#Usage-Notes)"), '<p><a href="#" data-anchor="md-usage-notes">usage</a></p>');
  assert.deepEqual(linkTarget("src/app.ts", "README.md"), { kind: "file", path: "src/app.ts" });
});

test("images: only http(s), lazy and without referrer; a relative image shows its alt text", () => {
  assert.equal(md("![logo](https://example.com/logo.png)"), '<p><img src="https://example.com/logo.png" alt="logo" loading="lazy" referrerpolicy="no-referrer"></p>');
  assert.equal(md("![diagram](docs/arch.png)"), '<p><span class="img-alt">diagram</span></p>');
  assert.equal(md("[![badge](https://example.com/b.svg)](https://example.com)"), '<p><a href="https://example.com" target="_blank" rel="noopener noreferrer"><img src="https://example.com/b.svg" alt="badge" loading="lazy" referrerpolicy="no-referrer"></a></p>');
});

test("horizontal rules end paragraphs", () => {
  assert.equal(md("---"), "<hr>");
  assert.equal(md("a\n* * *\nb"), "<p>a</p>\n<hr>\n<p>b</p>");
  assert.equal(md("___"), "<hr>");
});

test("GitHub tables with alignment, escaped pipes and short rows", () => {
  assert.equal(
    md("| Name | Size | Note |\n|:-----|-----:|:----:|\n| `a\\|b` | 1 | **x** |\n| c |"),
    '<div class="table"><table>\n<thead><tr><th class="al-l">Name</th><th class="al-r">Size</th><th class="al-c">Note</th></tr></thead>\n<tbody>\n<tr><td class="al-l"><code>a|b</code></td><td class="al-r">1</td><td class="al-c"><strong>x</strong></td></tr>\n<tr><td class="al-l">c</td><td class="al-r"></td><td class="al-c"></td></tr>\n</tbody>\n</table></div>',
  );
  assert.equal(md("a | b\n--|--"), '<div class="table"><table>\n<thead><tr><th>a</th><th>b</th></tr></thead>\n</table></div>');
  assert.equal(md("a | b\nnot a delimiter"), "<p>a | b\nnot a delimiter</p>");
});

test("XSS: raw HTML and <script> show as text", () => {
  const html = md("<script>alert(1)</script>\n\n<div onclick=\"alert(1)\">x</div>");
  assert.equal(html, "<p>&lt;script&gt;alert(1)&lt;/script&gt;</p>\n<p>&lt;div onclick=&quot;alert(1)&quot;&gt;x&lt;/div&gt;</p>");
  assertSafe(html);
  assertSafe(md("# <script>alert(1)</script>\n- <b>x</b>\n> <iframe src=x>\n\n| <svg onload=alert(1)> |\n|---|\n| <style>*{}</style> |"));
});

test("XSS: <img onerror> and HTML in image alt or link title stay inert", () => {
  const html = md('<img src=x onerror=alert(1)>\n\n![a" onerror="alert(1)](https://example.com/x.png)\n\n[t](https://example.com "<b onclick=\'x\'>")');
  assert.doesNotMatch(html, /<img src=x/);
  assert.match(html, /alt="a&quot; onerror=&quot;alert\(1\)"/);
  assert.match(html, /title="&lt;b onclick=&#39;x&#39;&gt;"/);
  assertSafe(html);
});

test("XSS: javascript:, data:, vbscript: and disguised schemes never become links or images", () => {
  for (const url of ["javascript:alert(1)", "JaVaScRiPt:alert(1)", " javascript:alert(1)", "java\tscript:alert(1)", "&#106;avascript:alert(1)", "data:text/html,<script>alert(1)</script>", "vbscript:msgbox(1)", "//evil.example/x", "file:///etc/passwd"]) {
    const html = md(`[x](<${url}>) [y](${url}) ![z](${url}) <${url}>`);
    assert.doesNotMatch(html, /<a |<img /, `rendered a link or image for ${JSON.stringify(url)}: ${html}`);
    assertSafe(html);
  }
  assert.equal(md("[x](javascript:alert(1))"), "<p>x</p>");
  // Entities are not decoded in URLs: without a scheme this is a (missing) file of the project, `#58;…` its fragment.
  assert.equal(md("[x](javascript&#58;alert(1))"), '<p><a href="#" data-path="javascript&amp;">x</a></p>');
  assert.equal(linkTarget("javascript:alert(1)", "README.md"), null);
});

test("XSS: quotes in URLs cannot break out of the attribute", () => {
  const html = md('[x](https://example.com/"onmouseover="alert(1)) <https://example.com/"onfocus="x>');
  assert.doesNotMatch(html, /"on(mouseover|focus)=/);
  assertSafe(html);
});

test("DoS: pathological single lines render in under a second", () => {
  const tick = "`";
  for (const [name, src] of [
    ["unclosed links", "[a](".repeat(12500)],
    ["unclosed images", "![a](".repeat(10000)],
    ["padded code span", tick + " " + "a".repeat(50000) + tick],
    ["url with trailing dots", "https://x" + ".".repeat(50000) + "a"],
    ["email autolink dots", "<a@" + "a.".repeat(25000)],
    ["table delimiter spaces", "a|b\n-" + " ".repeat(50000) + "x"],
  ] as const) {
    const t = performance.now();
    renderMarkdown(src, "README.md");
    assert.ok(performance.now() - t < 1000, `${name} took ${Math.round(performance.now() - t)} ms`);
  }
});

test("XSS: encoded, zero-width and backslash schemes never become links", () => {
  for (const src of ["[a](java\u200bscript:alert(1))", "[a](\ufeffjavascript:alert(1))", "[a](%6aavascript:alert(1))", "[a](blob:http://127.0.0.1/x)", "[a](tauri://localhost)", "![a](data:image/svg+xml,x)"]) {
    assert.doesNotMatch(md(src), /<a |<img /, src);
  }
  assert.equal(md("# __proto__"), '<h1 id="md-proto"><strong>proto</strong></h1>');
  assert.equal(linkTarget("/..", "README.md"), null);
});

test("percent-encoded :, \ or NUL in a relative link never yields a project path", () => {
  for (const href of ["javascript%3Aalert(1)", "a%5cb.md", "a%00.md", "a%0a.md", "x/%2e%2e%2f%2e%2e/y.md"]) {
    assert.equal(linkTarget(href, "docs/README.md"), null, href);
    assert.doesNotMatch(md(`[a](${href})`, "docs/README.md"), /data-path/, href);
  }
});
