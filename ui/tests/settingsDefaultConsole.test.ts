// S8 (L9, L11): Settings offers the device's default console — every kind of `GET /api/shells` (PowerShell, Command
// Prompt, Git Bash when installed, the WSL distro) plus "None", back to the Windows default of S6 — and reads and
// writes the same per-device key the "+" menu uses (`hydro.shellDefault.<machine>`), so both stay in sync.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  chooseDefault,
  clickShell,
  consoleBody,
  defaultConsoleChoices,
  defaultKey,
  defaultShell,
  forgetShells,
  machineShells,
  savedDefault,
  saveDefault,
  shellsOrToday,
  todayKinds,
} from "../src/lib/consoleMenu.ts";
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

test("the choice lists every kind of the machine, the Windows default first", () => {
  const { items } = defaultConsoleChoices(machine, null);
  // "None" is a row of its own (id null): it means the Windows default console of S6, not a console kind.
  assert.deepEqual(
    items.map((i) => i.id),
    [null, "powershell", "cmd", "git-bash", "wsl"],
  );
  assert.equal(items[0].id, null);
  assert.match(items[0].label, /Windows/);
  // The machine's own labels, unchanged: PowerShell, Command Prompt, Git Bash and the WSL distro.
  assert.deepEqual(
    items.slice(1).map((i) => i.label),
    ["PowerShell", "Command Prompt", "Git Bash", "Ubuntu (WSL)"],
  );
  // A machine without WSL or Git Bash simply lists fewer rows; "None" is always there.
  assert.deepEqual(defaultConsoleChoices([powershell], null).items.map((i) => i.id), [null, "powershell"]);
});

test("the checked row is the one the plus menu shows as default", () => {
  assert.equal(defaultConsoleChoices(machine, null).selected, null, "no choice yet: None is checked");
  assert.equal(defaultConsoleChoices(machine, "git-bash").selected, "git-bash");
  assert.equal(defaultConsoleChoices(machine, "wsl").selected, "wsl");
  // The choice is the menu's own default, not a second opinion: a kind the machine no longer offers leaves None.
  const withoutGit = machine.filter((s) => s.id !== "git-bash");
  assert.equal(defaultConsoleChoices(withoutGit, "git-bash").selected, null);
  assert.equal(defaultShell(withoutGit, "git-bash"), null);
  // Only the ids of the machine's kinds are selectable.
  assert.deepEqual(
    defaultConsoleChoices(machine, "cmd").items.filter((i) => i.id !== null).map((i) => i.id),
    machine.map((s) => s.id),
  );
});

test("a choice in Settings is kept where the plus menu reads it, and None forgets it", () => {
  const local = store();
  chooseDefault(local, "pc-1", "wsl");
  // Exactly the key the menu's "set as default" writes, and only that one.
  assert.deepEqual([...local.data.keys()], [defaultKey("pc-1")]);
  assert.equal(savedDefault(local, "pc-1"), "wsl");
  assert.equal(defaultConsoleChoices(machine, savedDefault(local, "pc-1")).selected, "wsl");
  // Another machine keeps its own.
  assert.equal(savedDefault(local, "pc-2"), null);
  // Choosing again replaces it, exactly as the menu does.
  chooseDefault(local, "pc-1", "cmd");
  assert.equal(savedDefault(local, "pc-1"), "cmd");
  // None goes back to the Windows default of S6: the key is removed, not written empty.
  chooseDefault(local, "pc-1", null);
  assert.equal(savedDefault(local, "pc-1"), null);
  assert.deepEqual([...local.data.keys()], []);
  assert.equal(defaultConsoleChoices(machine, savedDefault(local, "pc-1")).selected, null);
});

test("a daemon without the shells route offers today's kinds, default distro named", async () => {
  const old = async <T>(): Promise<T> => {
    throw Object.assign(new Error("HTTP 404: not found"), { status: 404 });
  };
  forgetShells("old");
  const withWsl = await shellsOrToday("old", old, async () => [
    { name: "Debian", default: false },
    { name: "Ubuntu", default: true },
  ]);
  assert.deepEqual(withWsl.map((s) => s.label), todayKinds("Ubuntu").map((k) => k.label));
  assert.deepEqual(withWsl.map((s) => s.id), ["powershell", "wsl"]);
  // No WSL at all: only the Windows console, and no invented kind.
  assert.deepEqual((await shellsOrToday("old", old, async () => [])).map((s) => s.id), ["powershell"]);
  // A live route wins over today's fallback.
  forgetShells("new");
  const live = await shellsOrToday(
    "new",
    async <T>() => machine as T,
    async () => [{ name: "Ubuntu", default: true }],
  );
  assert.deepEqual(live.map((s) => s.id), machine.map((s) => s.id));
});

// Preserve: the plain click on the new-console "+" (S6, L8) follows a choice made in Settings, with no other change.
test("the plus plain click opens the console chosen in Settings", () => {
  const local = store();
  chooseDefault(local, "pc-1", "git-bash");
  const kind = clickShell(machine, savedDefault(local, "pc-1"));
  assert.equal(kind.id, "git-bash");
  assert.deepEqual(consoleBody(kind), { command: gitBash.command });
  // A WSL choice comes through as the body WSL consoles always took.
  chooseDefault(local, "pc-1", "wsl");
  assert.deepEqual(consoleBody(clickShell(machine, savedDefault(local, "pc-1"))), { wsl: true });
  // None: the Windows default console at once, never the Windows/WSL question (S6).
  chooseDefault(local, "pc-1", null);
  const back = clickShell(machine, savedDefault(local, "pc-1"));
  assert.equal(back.id, "powershell");
  assert.notEqual(back.wsl, true);
  // The menu's own "set as default" (saveDefault) and this Settings choice stay the same key both ways.
  saveDefault(local, "pc-1", "cmd");
  assert.equal(defaultConsoleChoices(machine, savedDefault(local, "pc-1")).selected, "cmd");
  assert.deepEqual([...local.data.keys()], [defaultKey("pc-1")]);
});
