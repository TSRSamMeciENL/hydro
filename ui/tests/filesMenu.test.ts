// Download from the desktop's Archivos (odd/tasks/remote-clipboard.md S1c): the phone's row sheet offers "Descargar", and
// the desktop's right-click menu must offer it too, for a file of this machine or a paired one.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../src/lib/Files.svelte", import.meta.url), "utf8");

test("the desktop's right-click menu downloads a file through the same download as the phone's sheet", () => {
  const at = src.indexOf('aria-label="Acciones de {entry.name}"');
  const menu = src.slice(at, src.indexOf("</div>", at));
  assert.match(menu, /\{#if !entry\.dir\}\s*<a role="menuitem"[^>]*href=\{downloadUrl\(token, space\.id, entry\.path\)\}[^>]*onclick=\{\(e\) => download\(e, entry\.path\)\}[^>]*download>.*Descargar<\/a>/s);
});
