import { test } from "node:test";
import assert from "node:assert/strict";
import { consoleBody, defaultKey, defaultShell, forgetShells, machineShells, savedDefault, saveDefault, todayKinds } from "../src/lib/consoleMenu.ts";
import type { Shell } from "../src/lib/api.ts";

/** An in-memory stand-in for localStorage. */
function store(initial: Record<string, string> = {}) {
  const data = new Map(Object.entries(initial));
  return {
    data,
    getItem: (k: string) => data.get(k) ?? null,
    setItem: (k: string, v: string) => void data.set(k, v),
    removeItem: (k: string) => void data.delete(k),
  };
}

const powershell: Shell = { id: "powershell", label: "PowerShell", command: ["powershell.exe", "-NoLogo"] };
const cmd: Shell = { id: "cmd", label: "Command Prompt", command: ["cmd.exe"] };
const gitBash: Shell = { id: "git-bash", label: "Git Bash", command: ["C:\\Program Files\\Git\\bin\\bash.exe", "--login", "-i"] };
const wsl: Shell = { id: "wsl", label: "Ubuntu (WSL)", wsl: true };
const machine = [powershell, cmd, gitBash, wsl];

test("the kinds of a machine come from the route, once per key", async () => {
  const calls: string[] = [];
  const api = async <T>(_token: string, method: string, path: string): Promise<T> => {
    calls.push(`${method} ${path}`);
    return machine as T;
  };
  forgetShells("key-1");
  assert.deepEqual(await machineShells("key-1", api), machine);
  // Kept: opening the menu again, or clicking "+" twice, asks the machine once.
  assert.deepEqual(await machineShells("key-1", api), machine);
  assert.deepEqual(calls, ["GET /shells"]);
});

test("a daemon without the route offers today's options instead", async () => {
  const api = async <T>(): Promise<T> => {
    throw Object.assign(new Error("HTTP 404: not found"), { status: 404 });
  };
  forgetShells("old");
  assert.equal(await machineShells("old", api), null);
  // Today's two options: the Windows console, and the WSL console only on a machine with WSL.
  assert.deepEqual(todayKinds(null).map((k) => k.id), ["powershell"]);
  assert.deepEqual(todayKinds("Ubuntu").map((k) => [k.id, k.wsl]), [["powershell", undefined], ["wsl", true]]);
  assert.match(todayKinds("Ubuntu")[1].label, /Ubuntu/);
  // Its bodies are the ones the client always sent: nothing (the daemon's default shell) and `{wsl: true}`.
  assert.deepEqual(consoleBody(todayKinds("Ubuntu")[0]), {});
  assert.deepEqual(consoleBody(todayKinds("Ubuntu")[1]), { wsl: true });
});

test("an unusable answer from the route is today's options too", async () => {
  forgetShells("odd");
  assert.equal(await machineShells("odd", async <T>() => ({ not: "a list" }) as T), null);
  forgetShells("empty");
  assert.equal(await machineShells("empty", async <T>() => [] as T), null);
});

test("the default is remembered per machine, and only for that machine", () => {
  const local = store();
  assert.equal(savedDefault(local, "pc-1"), null);
  saveDefault(local, "pc-1", "git-bash");
  assert.equal(savedDefault(local, "pc-1"), "git-bash");
  assert.equal(savedDefault(local, "pc-2"), null, "another machine has its own");
  assert.deepEqual([...local.data.keys()], [defaultKey("pc-1")]);
  // Choosing again replaces it; forgetting it goes back to today's behaviour.
  saveDefault(local, "pc-1", "cmd");
  assert.equal(savedDefault(local, "pc-1"), "cmd");
  saveDefault(local, "pc-1", null);
  assert.equal(savedDefault(local, "pc-1"), null);
  assert.equal(defaultShell(machine, savedDefault(local, "pc-1")), null);
});

test("a plain click opens the saved kind while the machine still has it", () => {
  assert.equal(defaultShell(machine, "git-bash")?.label, "Git Bash");
  assert.equal(defaultShell(machine, "wsl")?.id, "wsl");
  // No choice yet: today's behaviour, the Windows-or-WSL question on a machine with WSL.
  assert.equal(defaultShell(machine, null), null);
  // Git Bash uninstalled (or a kind an older daemon no longer lists): fall back too, never a broken console.
  const withoutGit = machine.filter((s) => s.id !== "git-bash");
  assert.equal(defaultShell(withoutGit, "git-bash"), null);
});

test("a kind's body is its own command, and the WSL kind keeps the body consoles always took", () => {
  assert.deepEqual(consoleBody(powershell), { command: ["powershell.exe", "-NoLogo"] });
  assert.deepEqual(consoleBody(gitBash), { command: gitBash.command });
  // The daemon starts the default distro itself: no command of the client's.
  assert.deepEqual(consoleBody(wsl), { wsl: true });
  assert.deepEqual(consoleBody({ id: "shell", label: "Shell" }), {});
});
