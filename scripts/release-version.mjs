#!/usr/bin/env node
// Sets one version in every place Hydro ships it, for the release workflow only:
// `node scripts/release-version.mjs 0.1.42 [repo root]`. The workflow never commits the result back, so each release
// run edits its own working tree. Plain Node, no dependency.
//
// The five files: both apps' tauri.conf.json, both app crates' `[package] version` and the workspace `[workspace.package]
// version`. Only the version strings change; every other byte stays as it was.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const VERSION = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;

const TARGETS = [
  { file: "apps/desktop/src-tauri/tauri.conf.json", kind: "json" },
  { file: "apps/mobile/src-tauri/tauri.conf.json", kind: "json" },
  { file: "apps/desktop/src-tauri/Cargo.toml", kind: "cargo", section: "package" },
  { file: "apps/mobile/src-tauri/Cargo.toml", kind: "cargo", section: "package" },
  { file: "Cargo.toml", kind: "cargo", section: "workspace.package" },
];

/** The top-level `"version"` of a tauri.conf.json. */
function setJsonVersion(text, version) {
  const pattern = /^([ \t]*"version"[ \t]*:[ \t]*")([^"]*)(")/m;
  const found = text.match(pattern);
  if (!found) {
    throw new Error('no top-level "version"');
  }
  return { text: text.replace(pattern, `$1${version}$3`), from: found[2] };
}

/** The `version` key of one Cargo.toml section (`package`, `workspace.package`). */
function setCargoVersion(text, section, version) {
  const lines = text.split("\n");
  const start = lines.findIndex((line) => line.trim() === `[${section}]`);
  if (start < 0) {
    throw new Error(`no [${section}] section`);
  }
  for (let i = start + 1; i < lines.length && !/^[ \t]*\[/.test(lines[i]); i++) {
    const found = lines[i].match(/^([ \t]*version[ \t]*=[ \t]*")([^"]*)(")/);
    if (found) {
      lines[i] = `${found[1]}${version}${found[3]}`;
      return { text: lines.join("\n"), from: found[2] };
    }
  }
  throw new Error(`[${section}] has no version`);
}

const [version, rootArg] = process.argv.slice(2);
if (!VERSION.test(version ?? "")) {
  const shown = version === undefined ? "" : ` "${version}"`;
  console.error(
    `release-version:${shown} is not a version: three dot-separated numbers without leading zeros, like 0.1.42`,
  );
  process.exit(1);
}

const defaultRoot = join(dirname(fileURLToPath(import.meta.url)), "..");
const root = resolve(rootArg ?? process.env.HYDRO_REPO_ROOT ?? defaultRoot);

try {
  // Read and compute every edit first, then write: a missing file or section leaves the tree untouched.
  const edits = TARGETS.map((target) => {
    const path = join(root, target.file);
    let text;
    try {
      text = readFileSync(path, "utf8");
    } catch (e) {
      throw new Error(`${path}: ${e.message}`);
    }
    const edit =
      target.kind === "json" ? setJsonVersion(text, version) : setCargoVersion(text, target.section, version);
    return { path, text: edit.text, from: edit.from };
  });
  for (const edit of edits) {
    writeFileSync(edit.path, edit.text);
  }
  console.log(`release-version: ${version} (was ${edits[0].from}) in ${edits.length} files`);
} catch (e) {
  console.error(`release-version: ${e.message}`);
  process.exit(1);
}
