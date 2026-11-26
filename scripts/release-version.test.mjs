// Tests for scripts/release-version.mjs, the CI step that gives the desktop app, the Android app and the workspace
// one version. Every test runs against a scratch copy of the five real files, never the repository itself.
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import test from "node:test";

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, "..");
const script = join(here, "release-version.mjs");

// The five files that carry a shipping version, in the order the script edits them.
const FILES = [
  "apps/desktop/src-tauri/tauri.conf.json",
  "apps/mobile/src-tauri/tauri.conf.json",
  "apps/desktop/src-tauri/Cargo.toml",
  "apps/mobile/src-tauri/Cargo.toml",
  "Cargo.toml",
];

const NEW = "9.8.7";

/** A scratch repo root holding only the five versioned files, plus the bytes they had before the run. */
function scratch() {
  const root = mkdtempSync(join(tmpdir(), "hydro-release-version-"));
  const before = new Map();
  for (const rel of FILES) {
    mkdirSync(join(root, dirname(rel)), { recursive: true });
    copyFileSync(join(repo, rel), join(root, rel));
    before.set(rel, readFileSync(join(root, rel), "utf8"));
  }
  return { root, before };
}

function run(args, env = {}) {
  const result = spawnSync(process.execPath, [script, ...args], {
    encoding: "utf8",
    env: { ...process.env, ...env },
  });
  return { status: result.status, stdout: result.stdout, stderr: result.stderr };
}

/** The version a file carries today, read independently of the script (JSON.parse / a plain section walk). */
function versionOf(rel, text) {
  if (rel.endsWith(".json")) {
    return JSON.parse(text).version;
  }
  const section = rel === "Cargo.toml" ? "workspace.package" : "package";
  const lines = text.split("\n");
  const start = lines.indexOf(`[${section}]`);
  assert.notEqual(start, -1, `${rel} has no [${section}] section`);
  for (let i = start + 1; i < lines.length && !lines[i].startsWith("["); i++) {
    const found = lines[i].match(/^version\s*=\s*"([^"]*)"/);
    if (found) {
      return found[1];
    }
  }
  assert.fail(`${rel} has no [${section}] version`);
}

test("sets the version in all five files and changes nothing else", (t) => {
  const { root, before } = scratch();
  t.after(() => rmSync(root, { recursive: true, force: true }));

  const result = run([NEW, root]);

  assert.equal(result.status, 0, result.stderr);
  for (const rel of FILES) {
    const original = before.get(rel);
    const updated = readFileSync(join(root, rel), "utf8");
    const old = versionOf(rel, original);
    assert.notEqual(old, NEW, `${rel} already said ${NEW}`);
    // Replacing the new version by the old one must reproduce the original file byte for byte: only the version
    // string moved.
    assert.equal(updated.split(NEW).join(old), original, `${rel} changed more than its version`);
    assert.equal(updated.split(old).join(NEW), updated, `${rel} still contains ${old}`);
    assert.equal(versionOf(rel, updated), NEW, `${rel} was not updated`);
  }
});

test("accepts the repository root from HYDRO_REPO_ROOT", (t) => {
  const { root } = scratch();
  t.after(() => rmSync(root, { recursive: true, force: true }));

  const result = run(["1.0.0"], { HYDRO_REPO_ROOT: root });

  assert.equal(result.status, 0, result.stderr);
  for (const rel of FILES) {
    assert.equal(versionOf(rel, readFileSync(join(root, rel), "utf8")), "1.0.0", `${rel} was not updated`);
  }
});

test("refuses anything that is not x.y.z, with one stderr line, and leaves the files untouched", (t) => {
  const { root, before } = scratch();
  t.after(() => rmSync(root, { recursive: true, force: true }));

  for (const invalid of ["1.2", "v1.2.3", "01.2.3", "1.2.3-beta", "", "1.2.3.4", "1..3", "0.1.-2"]) {
    const result = run([invalid, root]);
    assert.equal(result.status, 1, `"${invalid}" was accepted`);
    assert.equal(result.stdout, "", `"${invalid}" printed to stdout`);
    assert.equal(result.stderr.trimEnd().split("\n").length, 1, `"${invalid}" printed ${result.stderr}`);
    for (const rel of FILES) {
      assert.equal(readFileSync(join(root, rel), "utf8"), before.get(rel), `"${invalid}" touched ${rel}`);
    }
  }
});

test("refuses a missing version argument", (t) => {
  const { root, before } = scratch();
  t.after(() => rmSync(root, { recursive: true, force: true }));

  const result = run([], { HYDRO_REPO_ROOT: root });

  assert.equal(result.status, 1);
  assert.equal(result.stderr.trimEnd().split("\n").length, 1, result.stderr);
  for (const rel of FILES) {
    assert.equal(readFileSync(join(root, rel), "utf8"), before.get(rel), `touched ${rel}`);
  }
});

test("fails without writing when a versioned file is missing", (t) => {
  const { root, before } = scratch();
  t.after(() => rmSync(root, { recursive: true, force: true }));
  rmSync(join(root, "apps/mobile/src-tauri/Cargo.toml"));
  before.delete("apps/mobile/src-tauri/Cargo.toml");

  const result = run([NEW, root]);

  assert.equal(result.status, 1);
  assert.equal(result.stderr.trimEnd().split("\n").length, 1, result.stderr);
  for (const [rel, original] of before) {
    assert.equal(readFileSync(join(root, rel), "utf8"), original, `touched ${rel} before failing`);
  }
});

test("a Cargo.toml without the expected section is an error, never a silent pass", (t) => {
  const { root } = scratch();
  t.after(() => rmSync(root, { recursive: true, force: true }));
  writeFileSync(join(root, "Cargo.toml"), '[workspace]\nmembers = []\n');

  const result = run([NEW, root]);

  assert.equal(result.status, 1);
  assert.equal(result.stderr.trimEnd().split("\n").length, 1, result.stderr);
});
