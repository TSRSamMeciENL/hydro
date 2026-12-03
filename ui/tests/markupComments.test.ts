// odd/tasks/hydro-floating.md S9 (T9 defect B1): a `//` line outside <script> is not a comment to Svelte — it is a
// text node, so the component renders it over the page (LoadBar and Skeleton did, in every progress bar and skeleton).
// Component comments live inside <script> or in a <!-- --> block; this walks every component so a new one cannot slip in.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const SRC = fileURLToPath(new URL("../src/", import.meta.url));

function svelteFiles(dir = SRC): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const path = join(dir, e.name);
    if (e.isDirectory()) return svelteFiles(path);
    return e.name.endsWith(".svelte") ? [path] : [];
  });
}

/** What Svelte renders as the component's markup: the script, the styles and the HTML comments removed. */
function markup(src: string): string {
  return src
    .replace(/<script\b[^>]*>[\s\S]*?<\/script>/g, "")
    .replace(/<style\b[^>]*>[\s\S]*?<\/style>/g, "")
    .replace(/<!--[\s\S]*?-->/g, "");
}

test("no component leaves a `//` comment in its markup, where Svelte renders it as page text (B1, S9)", () => {
  const files = svelteFiles();
  assert.ok(files.length > 20, `the walk finds the components (found ${files.length})`);
  const bad = files.filter((file) => /^\s*\/\/ /m.test(markup(readFileSync(file, "utf8"))));
  assert.deepEqual(bad.map((file) => file.slice(SRC.length)), [], "these components would draw a comment line");
});

test("the loading components keep their explanation, inside their scripts (B1, S9)", () => {
  for (const file of ["lib/LoadBar.svelte", "lib/Skeleton.svelte"]) {
    const src = readFileSync(join(SRC, file), "utf8");
    const script = src.slice(src.indexOf("<script"), src.indexOf("</script>"));
    assert.match(script, /\/\/ /, `${file} keeps its comment, in the script`);
    assert.ok(src.indexOf("// ") > src.indexOf("<script"), `${file}: the comment comes after the script opens`);
  }
});
