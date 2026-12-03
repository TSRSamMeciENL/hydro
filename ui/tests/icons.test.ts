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

test("file icons are chosen by extension, for the 16 file types of artboard 04", () => {
  const cases: [string, string][] = [
    ["main.ts", "f-ts"], ["App.tsx", "f-ts"],
    ["index.js", "f-js"], ["vite.config.mjs", "f-js"],
    ["Dashboard.vue", "f-vue"], ["App.svelte", "f-svelte"],
    ["git.rs", "f-rs"], ["tool.py", "f-py"], ["main.go", "f-go"],
    ["package.json", "f-json"], ["README.md", "f-md"],
    ["app.css", "f-css"], ["theme.scss", "f-css"],
    ["index.html", "f-html"], ["Cargo.toml", "f-toml"],
    ["ci.yml", "f-yaml"], ["ci.yaml", "f-yaml"],
    ["build.sh", "f-sh"], ["install.ps1", "f-sh"],
    ["yarn.lock", "f-lock"],
  ];
  for (const [name, icon] of cases) assert.equal(fileIcon(name), icon, name);
});

test("file icons also go by file name, ignore case and the directory part of a path", () => {
  assert.equal(fileIcon("Cargo.lock"), "f-lock");
  assert.equal(fileIcon("package-lock.json"), "f-lock", "a lock file wins over its .json extension");
  assert.equal(fileIcon(".gitignore"), "f-git");
  assert.equal(fileIcon(".gitattributes"), "f-git");
  assert.equal(fileIcon("ui/src/lib/API.TS"), "f-ts");
  assert.equal(fileIcon("C:\\repo\\ui\\App.svelte"), "f-svelte");
});

test("the exploded folder and the download card's glyphs ride in the lazy sprite, not the first load", () => {
  const lazy = readFileSync(new URL("../public/sprite-lazy.svg", import.meta.url), "utf8");
  const first = readFileSync(new URL("../src/lib/Sprite.svelte", import.meta.url), "utf8");
  for (const id of ["i-folder-open", "i-external", "i-download"]) {
    assert.match(lazy, new RegExp(`id="${id}"`), `${id} is in public/sprite-lazy.svg`);
    assert.doesNotMatch(first, new RegExp(`id="${id}"`), `${id} stays out of the first load`);
  }
});

test("folders use the folder icon, src/ its own, and anything unknown the generic file icon", () => {
  assert.equal(fileIcon("docs", true), "f-folder");
  assert.equal(fileIcon("ui/src", true), "f-folder-src");
  assert.equal(fileIcon("src", true), "f-folder-src");
  assert.equal(fileIcon("main.ts", true), "f-folder", "a folder named like a file is still a folder");
  assert.equal(fileIcon("LICENSE"), "f-file");
  assert.equal(fileIcon("photo.png"), "f-file");
  assert.equal(fileIcon(""), "f-file");
});
