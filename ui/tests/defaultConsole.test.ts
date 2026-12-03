// S6 (L7): a plain left click on the new-console "+" opens the device's default console, and without a saved default
// it opens the machine's Windows default console at once — never the Windows/WSL question. The right-click menu is
// unchanged: every kind of the machine, with this device's default checked.
import { test } from "node:test";
import assert from "node:assert/strict";
import { clickShell, consoleBody, defaultKey, defaultShell, forgetShells, machineShells, savedDefault, saveDefault, todayKinds } from "../src/lib/consoleMenu.ts";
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
/** A Windows machine with WSL installed: the list `GET /api/shells` answers, default kind first. */
const machine = [powershell, cmd, gitBash, wsl];

test("a plain click with no saved default opens the machine's Windows console at once", () => {
  // The machine with WSL used to ask here (L7). Now the click starts the Windows console nobody has to answer for.
  const kind = clickShell(machine, null);
  assert.equal(kind.id, "powershell");
  assert.equal(kind.wsl, undefined);
  // The body is that kind's own command, the Windows console the machine leads with.
  assert.deepEqual(consoleBody(kind), { command: ["powershell.exe", "-NoLogo"] });
  // Never the WSL console: that one carries no command of the client's and starts a distro.
  assert.notEqual(clickShell(machine, null).wsl, true);
});

test("the Windows default is the first kind the daemon lists, on any machine", () => {
  // The daemon puts its Windows default shell first; a machine that leads with Command Prompt opens that.
  assert.equal(clickShell([cmd, powershell, wsl], null).id, "cmd");
  // A daemon that is not Windows lists one kind (`shell`) and that is the machine's default console.
  const other: Shell = { id: "shell", label: "zsh", command: ["/bin/zsh"] };
  assert.equal(clickShell([other], null).id, "shell");
  assert.deepEqual(consoleBody(clickShell([other], null)), { command: ["/bin/zsh"] });
});

test("a saved default still wins on a plain click while the machine offers it", () => {
  assert.equal(clickShell(machine, "git-bash").id, "git-bash");
  assert.deepEqual(consoleBody(clickShell(machine, "git-bash")), { command: gitBash.command });
  // A saved WSL kind is honoured too: it keeps the body WSL consoles always took.
  assert.deepEqual(consoleBody(clickShell(machine, "wsl")), { wsl: true });
});

test("a saved kind the machine no longer offers falls back to Windows, not to the question", () => {
  const withoutGit = machine.filter((s) => s.id !== "git-bash");
  const kind = clickShell(withoutGit, "git-bash");
  assert.equal(kind.id, "powershell");
  assert.deepEqual(consoleBody(kind), { command: ["powershell.exe", "-NoLogo"] });
});

test("an older daemon without the shells route opens the Windows console instead of asking", async () => {
  const api = async <T>(): Promise<T> => {
    throw Object.assign(new Error("HTTP 404: not found"), { status: 404 });
  };
  forgetShells("old-click");
  assert.equal(await machineShells("old-click", api), null);
  // No list to pick from and no saved default: the daemon's own default shell, `{}`, opened straight away.
  const kind = clickShell(null, null);
  assert.equal(kind.id, "powershell");
  assert.equal(kind.wsl, undefined);
  assert.deepEqual(consoleBody(kind), {});
  // A default saved while a newer daemon was there: this one cannot honour it, so the Windows console, not a question.
  assert.deepEqual(consoleBody(clickShell(null, "git-bash")), {});
});

test("a plain click writes nothing: no default is invented for the device", () => {
  const local = store();
  const kind = clickShell(machine, savedDefault(local, "pc-1"));
  assert.equal(kind.id, "powershell");
  // The answer is not remembered, so the "+" keeps following the machine until the user sets a default on purpose.
  assert.deepEqual([...local.data.keys()], []);
  assert.equal(savedDefault(local, "pc-1"), null);
});

test("the right-click menu is unchanged: every kind, with this device's default checked", async () => {
  const api = async <T>(): Promise<T> => machine as T;
  forgetShells("key-menu");
  // The menu lists every kind the machine has, WSL included, with the saved default marked as chosen.
  assert.deepEqual(await machineShells("key-menu", api), machine);
  assert.equal(defaultShell(machine, "git-bash")?.id, "git-bash");
  // No default set: nothing is checked in the menu (`defaultShell` stays what the menu draws from).
  assert.equal(defaultShell(machine, null), null);
  // An older daemon's menu still offers today's two options, WSL console included.
  assert.deepEqual(todayKinds("Ubuntu").map((k) => k.id), ["powershell", "wsl"]);
  // And the device's default is still remembered per machine by the menu's "set as default".
  const local = store();
  saveDefault(local, "pc-1", "cmd");
  assert.equal(savedDefault(local, "pc-1"), "cmd");
  assert.deepEqual([...local.data.keys()], [defaultKey("pc-1")]);
});
