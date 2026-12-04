import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { agentIcon } from "../src/lib/icons.ts";
import { fileIcon } from "../src/lib/fileIcons.ts";

test("each known agent kind has its own icon; unknown or missing kinds use the generic one", () => {
  assert.equal(agentIcon("pi"), "a-pi");
  assert.equal(agentIcon("claude"), "a-claude");
  assert.equal(agentIcon("codex"), "a-codex");
  assert.equal(agentIcon("opencode"), "a-opencode");
  assert.equal(agentIcon("gemini"), "a-gemini");
  assert.equal(agentIcon("aider"), "a-aider");
  assert.equal(agentIcon("Claude"), "a-claude", "kinds are matched case-insensitively");
  assert.equal(agentIcon("cursor"), "i-agent");
  assert.equal(agentIcon(""), "i-agent");
  assert.equal(agentIcon(null), "i-agent");
});

// T11 fidelity (unique/tasks/hydro-floating-fidelity.md): the coloured letter badges of artboard 04 gave way to the
// mockup's outline set — one folder, one page, and the page's own mark for code, text and settings files.
test("tree and tab icons are the outline set, chosen by extension", () => {
  const cases: [string, string][] = [
    ["main.ts", "i-file-code"], ["App.tsx", "i-file-code"], ["index.js", "i-file-code"],
    ["vite.config.mjs", "i-file-code"], ["App.svelte", "i-file-code"], ["git.rs", "i-file-code"],
    ["tool.py", "i-file-code"], ["main.go", "i-file-code"], ["build.sh", "i-file-code"],
    ["README.md", "i-file-text"], ["CHANGELOG.md", "i-file-text"],
    ["package.json", "i-file-cog"], ["Cargo.toml", "i-file-cog"], ["ci.yml", "i-file-cog"], ["ci.yaml", "i-file-cog"],
    ["yarn.lock", "i-file-cog"], ["app.css", "i-file"], ["index.html", "i-file"], ["LICENSE", "i-file"], ["photo.png", "i-file"],
  ];
  for (const [name, icon] of cases) assert.equal(fileIcon(name), icon, name);
});

test("the icon also goes by file name, ignores case and the directory part of a path", () => {
  assert.equal(fileIcon("package-lock.json"), "i-file-cog", "a lock file is a settings file");
  assert.equal(fileIcon(".gitignore"), "i-file", "a known dotfile that is neither code nor text");
  assert.equal(fileIcon("ui/src/lib/API.TS"), "i-file-code");
  assert.equal(fileIcon("C:\\repo\\ui\\App.svelte"), "i-file-code");
});

test("the tree glyphs ride in fileIcons.ts, the chrome's in public/sprite-lazy.svg, none in the first load", () => {
  const lazy = readFileSync(new URL("../public/sprite-lazy.svg", import.meta.url), "utf8");
  const tree = readFileSync(new URL("../src/lib/fileIcons.ts", import.meta.url), "utf8");
  const first = readFileSync(new URL("../src/lib/Sprite.svelte", import.meta.url), "utf8");
  for (const id of ["i-folder", "i-file", "i-file-code", "i-file-text", "i-file-cog", "i-file-plus", "i-folder-plus"]) {
    assert.match(tree, new RegExp(`id="${id}"`), `${id} comes with the views that show files`);
    assert.doesNotMatch(first, new RegExp(`id="${id}"`), `${id} stays out of the first load`);
  }
  for (const id of ["i-folder-open", "i-external", "i-download"]) {
    assert.match(lazy, new RegExp(`id="${id}"`), `${id} is in public/sprite-lazy.svg`);
    assert.doesNotMatch(first, new RegExp(`id="${id}"`), `${id} stays out of the first load`);
  }
});

test("folders use one outline folder, and anything unknown the plain page", () => {
  assert.equal(fileIcon("docs", true), "i-folder");
  assert.equal(fileIcon("ui/src", true), "i-folder", "src/ is no longer its own coloured badge");
  assert.equal(fileIcon("src", true), "i-folder");
  assert.equal(fileIcon("main.ts", true), "i-folder", "a folder named like a file is still a folder");
  assert.equal(fileIcon("LICENSE"), "i-file");
  assert.equal(fileIcon(""), "i-file");
});
