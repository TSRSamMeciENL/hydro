// The phone's download card (odd/tasks/hydro-floating.md S11, artboard 17 screens 1-3) and the files/changes panel
// leftovers: S5's git amber instead of the waiting violet, S8's equal panel density and the files tree's first-load
// skeleton (S9).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const lib = (name: string) => readFileSync(new URL(`../src/lib/${name}`, import.meta.url), "utf8");
const style = (name: string) => ((lib(name).match(/<style>([\s\S]*?)<\/style>/) ?? ["", ""])[1]).replace(/\/\*[\s\S]*?\*\//g, "");
const markup = (name: string) => {
  const full = lib(name);
  return full.slice(0, full.indexOf("<style>"));
};

const card = lib("DownloadCard.svelte");
const cardStyle = style("DownloadCard.svelte");
const cardMarkup = markup("DownloadCard.svelte");

test("the card floats above the bottom with the name, the running line, the percentage and a cancel button", () => {
  assert.match(cardStyle, /\.dlc \{[^}]*position: fixed/, "it floats over the file list");
  assert.match(cardStyle, /\.dlc \{[^}]*left: 12px[^}]*right: 12px[^}]*bottom: 20px/s, "the artboard's inset");
  assert.match(cardStyle, /\.dlc \{[^}]*background: var\(--surface-high\)/, "on the popover surface");
  assert.match(cardStyle, /\.dlc \{[^}]*border: 1px solid var\(--panel-line\)/, "with the floating panel edge");
  assert.match(cardStyle, /\.dlc \{[^}]*border-radius: var\(--r-lg\)/, "and its radius");
  assert.match(cardMarkup, /role="status"/);
  assert.match(cardMarkup, /aria-live="polite"/);
  assert.match(cardMarkup, /"Cancelar descarga"/, "the ✕ cancels the running transfer");
  assert.match(cardMarkup, /<Icon name="i-close"/);
  assert.match(cardMarkup, /\{name\}/, "the file name");
  assert.match(cardMarkup, /progressLabel\(/, "the X de Y MB · N MB/s line comes from the tested math");
  assert.match(cardMarkup, /\{value\}%/, "the percentage is shown");
});

test("the bar is a real progressbar with aria-valuenow, 6 px tall in --primary", () => {
  assert.match(cardMarkup, /role="progressbar"/);
  assert.match(cardMarkup, /aria-valuenow=\{/, "its value follows the transfer");
  assert.match(cardMarkup, /aria-valuemin="0"/);
  assert.match(cardMarkup, /aria-valuemax="100"/);
  assert.match(cardStyle, /\.prog \{[^}]*height: 6px/s);
  assert.match(cardStyle, /\.prog \{[^}]*border-radius: var\(--r-full\)/);
  assert.match(cardStyle, /\.prog span \{[^}]*background: var\(--primary\)/);
  assert.match(cardStyle, /background: var\(--surface-highest\)/, "the track");
});

test("when done it says Guardado en Descargas and offers Abrir and Ver en Descargas", () => {
  assert.match(cardMarkup, /Guardado en/);
  assert.match(cardMarkup, /folderLabel\(/, "the Android folder reads Descargas");
  assert.match(cardMarkup, /Ver en Descargas/);
  assert.match(cardMarkup, /Abrir/);
  assert.match(cardMarkup, /name="i-folder-open"/, "the artboard's folder-open icon");
  assert.match(cardMarkup, /name="i-external"/, "Abrir leaves Hydro, so it is the external-link glyph");
  assert.match(cardMarkup, /name="i-check"/, "the success tick");
  assert.match(cardMarkup, /onsave|onopen|ondownloads/, "the actions are handed in by Files");
});

const files = lib("Files.svelte");
const filesStyle = style("Files.svelte");
const filesMarkup = markup("Files.svelte");
const changes = lib("Changes.svelte");
const changesStyle = style("Changes.svelte");

test("the phone download runs through the streamed transfer, while the desktop keeps today's link", () => {
  assert.match(files, /import DownloadCard from "\.\/DownloadCard\.svelte"/);
  assert.match(files, /filesBridge/, "the app's save bridge decides the phone path");
  assert.match(files, /downloadToDevice\(/);
  assert.match(files, /downloadStream\(/, "a phone browser also streams, then saves with a blob link");
  assert.match(files, /new AbortController\(\)/, "the ✕ cancels the request");
  assert.match(files, /if \(!bridge && !phoneUi\)/, "desktop downloads keep their plain anchor");
  assert.match(files, /downloadClick\(e, token, space\.id, path\)/, "and its today's fetch");
  assert.match(filesMarkup, /\{#if transfer\}<DownloadCard/, "the card is the lazy panel's own chunk");
  assert.match(filesMarkup, /oncancel=/);
  assert.match(filesMarkup, /onopen=/);
  assert.match(filesMarkup, /ondownloads=/);
});

test("modified files read the git amber in both panels, never the waiting violet (S5)", () => {
  assert.doesNotMatch(filesStyle, /var\(--waiting\)/, "Files has no waiting colour");
  assert.doesNotMatch(changesStyle, /var\(--waiting\)/, "Changes has no waiting colour");
  assert.match(filesStyle, /\.row\.mod \.name \{[^}]*var\(--git-mod\)/);
  assert.match(filesStyle, /\.g\.mod \{[^}]*var\(--git-mod\)/);
  assert.doesNotMatch(filesStyle, /\.dotg \{/, "folders carry no change dot any more (artboard 01)");
  assert.match(changesStyle, /\.nm\.mod \{[^}]*var\(--git-mod\)/);
});

test("the right panel matches the left drawer: one header, one search field, 26 px rows at 13 px (S8)", () => {
  assert.match(filesStyle, /\.rhead \{[^}]*height: 44px/, "the drawer's brand-row height");
  assert.match(filesStyle, /\.filter \{[^}]*height: 30px/s, "the drawer's 30 px field");
  assert.match(filesStyle, /\.filter \{[^}]*margin: 8px 10px/);
  assert.match(filesStyle, /\.row \{[^}]*height: var\(--tree-row\)/);
  assert.match(filesStyle, /\.row \{[^}]*font: 13px/);
  assert.match(filesStyle, /\.rowline \{[^}]*margin: 0 6px/, "the list padding of the drawer's rows");
  assert.match(changesStyle, /\.row \{[^}]*height: var\(--tree-row\)/);
  assert.match(changesStyle, /\.row \{[^}]*font: 13px/);
  assert.match(changesStyle, /\.row \{[^}]*margin: 0 6px/);
});

test("the files tree shows its own first-load skeleton and the 2 px bar (S9)", () => {
  assert.match(files, /from "\.\/loading"/);
  assert.match(files, /beginLoad\(/);
  assert.match(files, /finishLoad\(/);
  assert.match(files, /loadView\(/);
  assert.match(files, /from "\.\/Skeleton\.svelte"/);
  assert.match(files, /from "\.\/LoadBar\.svelte"/);
  assert.match(filesMarkup, /aria-busy="true"/);
  assert.match(filesMarkup, /<LoadBar label="Cargando archivos"/);
  assert.match(filesMarkup, /Reintentar/);
  assert.match(filesStyle, /\.skrow \{[^}]*height: var\(--tree-row\)/s);
});

test("the folder menu's explorer action uses the folder-open glyph", () => {
  const reveal = filesMarkup.split("\n").filter((line) => line.includes("openInExplorer(entry)") && line.includes("<button"));
  assert.equal(reveal.length, 2, "the touch sheet and the desktop menu");
  for (const line of reveal) assert.match(line, /<Icon name="i-folder-open"/, "Abrir en el Explorador");
});
