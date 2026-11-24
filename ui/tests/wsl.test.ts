import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { Space } from "../src/lib/api.ts";
import { pickerRoots, rootEntry, wslDistro } from "../src/lib/wsl.ts";
import { consoleBody, distros, type WslDistro } from "../src/lib/wslConsole.ts";

const space = (cwd: string, wsl?: Space["wsl"]): Space => ({ id: "s1", name: "proj", cwd, consoles: [], ...(wsl ? { wsl } : {}) });
const ubuntu: WslDistro[] = [{ name: "Debian", default: false }, { name: "Ubuntu-24.04", default: true }];

test("a WSL path names its distro: \\\\wsl.localhost or \\\\wsl$, either slash, any case", () => {
  assert.equal(wslDistro("\\\\wsl.localhost\\Ubuntu-24.04\\home\\francisco\\proj"), "Ubuntu-24.04");
  assert.equal(wslDistro("\\\\wsl.localhost\\Ubuntu-24.04"), "Ubuntu-24.04");
  assert.equal(wslDistro("\\\\WSL$\\Debian\\srv"), "Debian");
  assert.equal(wslDistro("//wsl.localhost/Ubuntu-24.04/home"), "Ubuntu-24.04");
  assert.equal(wslDistro("C:\\proyectos\\hydro"), null);
  assert.equal(wslDistro("\\\\server\\share\\wsl.localhost"), null);
  assert.equal(wslDistro("\\\\wsl.localhost\\"), null);
});

test("picker roots: drives as they are, distros as `<distro> (WSL)`, whether the daemon sends a path or a name and path", () => {
  assert.deepEqual(rootEntry("C:\\"), { name: "C:\\", path: "C:\\", wsl: false });
  assert.deepEqual(rootEntry("\\\\wsl.localhost\\Ubuntu-24.04"), { name: "Ubuntu-24.04 (WSL)", path: "\\\\wsl.localhost\\Ubuntu-24.04", wsl: true });
  assert.deepEqual(rootEntry({ name: "Ubuntu-24.04 (WSL)", path: "\\\\wsl.localhost\\Ubuntu-24.04" }), { name: "Ubuntu-24.04 (WSL)", path: "\\\\wsl.localhost\\Ubuntu-24.04", wsl: true });
  assert.deepEqual(rootEntry({ name: "D:\\", path: "D:\\" }), { name: "D:\\", path: "D:\\", wsl: false });
});

test("the picker lists `named_roots` when the daemon sends them, else the plain `roots` of an older daemon", () => {
  const wslRoot = "\\\\wsl.localhost\\Ubuntu-24.04";
  assert.deepEqual(pickerRoots({ roots: ["C:\\", wslRoot], named_roots: [{ name: "C:\\", path: "C:\\" }, { name: "Ubuntu-24.04 (WSL)", path: wslRoot }] }), [
    { name: "C:\\", path: "C:\\", wsl: false },
    { name: "Ubuntu-24.04 (WSL)", path: wslRoot, wsl: true },
  ]);
  assert.deepEqual(pickerRoots({ roots: ["C:\\", "D:\\"] }), [
    { name: "C:\\", path: "C:\\", wsl: false },
    { name: "D:\\", path: "D:\\", wsl: false },
  ]);
});

test("the WSL badge covers a cwd with mixed slashes (\\\\WSL$/…), and no Windows path gets one", () => {
  // The badge is drawn in CSS from the row's `title` (the cwd, `app.css`), so a cwd the daemon accepts but no
  // selector prefixes (backslashes first, then a slash) had no badge (phase 16 A3).
  const css = readFileSync(new URL("../src/app.css", import.meta.url), "utf8");
  const prefixes = [...css.matchAll(/\[title\^="((?:[^"\\]|\\.)*)"\s+i\]/g)].map((m) => m[1].replace(/\\(.)/g, "$1"));
  assert.ok(prefixes.length > 0, "the badge selectors are attribute prefixes");
  const badge = (title: string) => prefixes.some((p) => title.toLowerCase().startsWith(p.toLowerCase()));
  for (const title of ["\\\\wsl.localhost\\Ubuntu-24.04\\home", "\\\\WSL$/Ubuntu-24.04/home", "\\\\wsl.localhost/Ubuntu-24.04", "//wsl.localhost\\Ubuntu-24.04", "//WSL$/Ubuntu-24.04/"]) {
    assert.ok(badge(title), `no WSL badge for ${title}`);
  }
  assert.ok(!badge("C:\\proyectos\\hydro"), "a Windows path gets no badge");
});

test("the distros come from GET /api/wsl/distros once per key; an older daemon's 404 or any failure means no WSL and is asked again", async () => {
  const calls: string[] = [];
  let answer: () => Promise<unknown> = async () => ubuntu;
  const api = <T>(token: string, method: string, path: string): Promise<T> => {
    calls.push(`${token} ${method} ${path}`);
    return answer() as Promise<T>;
  };
  assert.deepEqual(await distros("k1", api), ubuntu);
  assert.deepEqual(await distros("k1", api), ubuntu);
  assert.deepEqual(calls, ["k1 GET /wsl/distros"], "a key's list is kept");

  answer = async () => {
    throw new Error("not found");
  };
  assert.deepEqual(await distros("old", api), []);
  assert.deepEqual(await distros("old", api), []);
  assert.equal(calls.filter((c) => c.startsWith("old ")).length, 2, "a failure is not kept");

  answer = async () => [];
  assert.deepEqual(await distros("nowsl", api), []);
});

test("a new console asks Windows or WSL only in a Windows space on a machine with WSL", async () => {
  const asked: string[] = [];
  const choose = (pick: "windows" | "wsl" | null) => async (distro: string) => {
    asked.push(distro);
    return pick;
  };
  assert.deepEqual(await consoleBody(space("C:\\p"), [], choose("wsl")), {}, "no WSL: a plain console, nothing asked");
  assert.deepEqual(await consoleBody(space("\\\\wsl.localhost\\Ubuntu-24.04\\home\\p", { distro: "Ubuntu-24.04", path: "/home/p" }), ubuntu, choose("wsl")), {}, "a WSL space's consoles are WSL already");
  assert.deepEqual(asked, []);

  assert.deepEqual(await consoleBody(space("C:\\p"), ubuntu, choose("windows")), {});
  assert.deepEqual(await consoleBody(space("C:\\p"), ubuntu, choose("wsl")), { wsl: true });
  assert.equal(await consoleBody(space("C:\\p"), ubuntu, choose(null)), null, "cancel opens nothing");
  assert.deepEqual(asked, ["Ubuntu-24.04", "Ubuntu-24.04", "Ubuntu-24.04"], "the default distro is named");

  asked.length = 0;
  await consoleBody(space("C:\\p"), [{ name: "Debian", default: false }], choose("wsl"));
  assert.deepEqual(asked, ["Debian"], "without a default, the first distro");
});

test("every WSL badge selector draws ::after, never styles the row itself", () => {
  const css = readFileSync(new URL("../src/app.css", import.meta.url), "utf8");
  const rule = css.split("}").find((r) => r.includes('content: "WSL"'));
  assert.ok(rule, "the badge rule exists");
  const selectors = rule.slice(0, rule.indexOf("{")).replace(/\/\*[\s\S]*?\*\//g, "").split(/,(?![^(]*\))/).map((s) => s.trim()).filter(Boolean);
  for (const s of selectors) assert.ok(s.endsWith("::after"), `badge selector without ::after: ${s}`);
});
