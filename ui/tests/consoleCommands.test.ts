// S6 (T6): Ajustes → "Consolas y agentes" owns the console and agent commands, their defaults and what the tab strip's
// "+" does. The commands are plain text (the design's "el comando es texto"), so this module is the one place that
// turns a line into the `CreateConsole` body the daemon already takes, and the one place that stores the settings, in
// the same per-device-per-machine corner as the old "Consola predeterminada".
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  EMPTY_COMMAND,
  EMPTY_NAME,
  addCustom,
  agentDefault,
  agentEntries,
  commandOf,
  consoleDefault,
  consoleEntries,
  customEntries,
  defaultEntry,
  entryIcon,
  parseCommand,
  pickerGroups,
  plusAction,
  plusMode,
  removeCustom,
  setAgentDefault,
  setCommand,
  setConsoleDefault,
  setPlusMode,
  startBody,
  updateCustom,
} from "../src/lib/consoleCommands.ts";
import { defaultKey, savedDefault, saveDefault } from "../src/lib/consoleMenu.ts";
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
/** The list `GET /api/shells` answers on this machine, default kind first. */
const machine = [powershell, cmd, gitBash, wsl];
const distros = [
  { name: "Debian", default: false },
  { name: "Ubuntu-24.04", default: true },
];

test("a command is text: it is split into the program and its arguments, quotes kept whole", () => {
  assert.deepEqual(parseCommand("pwsh -NoLogo"), ["pwsh", "-NoLogo"]);
  assert.deepEqual(parseCommand("claude --permission-mode plan"), ["claude", "--permission-mode", "plan"]);
  // A quoted argument stays one argument, spaces inside included.
  assert.deepEqual(parseCommand('bash -c "echo hola mundo"'), ["bash", "-c", "echo hola mundo"]);
  // Surrounding and repeated spaces are not arguments.
  assert.deepEqual(parseCommand("  git   status  "), ["git", "status"]);
  // Nothing typed: no program at all, never an argument made of spaces (the daemon refuses that).
  assert.deepEqual(parseCommand(""), []);
  assert.deepEqual(parseCommand("   "), []);
});

test("the consoles Ajustes lists come from the machine, named in Spanish", () => {
  const local = store();
  const entries = consoleEntries(machine, distros, local, "pc-1");
  // Every kind the daemon offers, its own command (an absolute Git Bash path included), the WSL distros as their own
  // rows: "WSL distros when present".
  assert.deepEqual(
    entries.map((e) => e.label),
    ["PowerShell", "Símbolo del sistema", "Git Bash", "Debian (WSL)", "Ubuntu-24.04 (WSL)"],
  );
  assert.deepEqual(
    entries.map((e) => e.command),
    ["powershell.exe -NoLogo", "cmd.exe", "C:\\Program Files\\Git\\bin\\bash.exe --login -i", "wsl -d Debian", "wsl -d Ubuntu-24.04"],
  );
  assert.deepEqual(
    entries.map((e) => e.kind),
    ["console", "console", "console", "console", "console"],
  );
  // The daemon's own default distro keeps the `{wsl: true}` body consoles always took; another distro is a plain
  // command line, since only the default one is what the daemon starts without `-d`.
  assert.deepEqual(startBody(local, "pc-1", entries[4]), { wsl: true });
  assert.deepEqual(startBody(local, "pc-1", entries[3]), { command: ["wsl", "-d", "Debian"] });
  // A Windows kind starts its own command.
  assert.deepEqual(startBody(local, "pc-1", entries[1]), { command: ["cmd.exe"] });
});

test("a daemon without the shells route still lists the consoles of the design", () => {
  const local = store();
  const entries = consoleEntries(null, distros, local, "pc-1");
  assert.deepEqual(
    entries.map((e) => e.label),
    ["PowerShell", "Símbolo del sistema", "Git Bash", "Debian (WSL)", "Ubuntu-24.04 (WSL)"],
  );
  assert.deepEqual(
    entries.map((e) => e.command),
    ["pwsh -NoLogo", "cmd", "bash --login", "wsl -d Debian", "wsl -d Ubuntu-24.04"],
  );
  assert.deepEqual(startBody(local, "pc-1", entries[0]), { command: ["pwsh", "-NoLogo"] });
});

test("the agents are the ones the design lists, each with its command", () => {
  const entries = agentEntries(store(), "pc-1");
  assert.deepEqual(
    entries.map((e) => e.label),
    ["gentle-shell", "Claude Code", "Codex", "OpenCode", "Gemini CLI"],
  );
  assert.deepEqual(
    entries.map((e) => e.command),
    ["gentle-shell", "claude", "codex", "opencode", "gemini"],
  );
  assert.ok(entries.every((e) => e.kind === "agent"));
  // The agent starts as a plain command in the space's folder: its state is the daemon's process/hook detection.
  assert.deepEqual(startBody(store(), "pc-1", entries[1]), { command: ["claude"] });
});

test("an edited command is what starts, and an empty one is refused in Spanish", () => {
  const local = store();
  const entries = consoleEntries(machine, distros, local, "pc-1");
  setCommand(local, "pc-1", entries[1], "cmd /K echo hola");
  assert.equal(commandOf(local, "pc-1", entries[1]), "cmd /K echo hola");
  assert.deepEqual(startBody(local, "pc-1", entries[1]), { command: ["cmd", "/K", "echo", "hola"] });
  // The edit is this device's, for this machine: another one keeps the machine's own command.
  assert.equal(commandOf(local, "pc-2", entries[1]), "cmd.exe");

  // Nothing to run: the body is never sent, and the reason is a specific Spanish sentence.
  setCommand(local, "pc-1", entries[1], "   ");
  assert.equal(EMPTY_COMMAND, "El comando no puede estar vacío");
  assert.throws(() => startBody(local, "pc-1", entries[1]), /El comando no puede estar vacío/);
  // The WSL row edited into another distro stops being `{wsl: true}`: it starts what the user wrote.
  const wslEntry = entries[4];
  setCommand(local, "pc-1", wslEntry, "wsl -d Debian");
  assert.deepEqual(startBody(local, "pc-1", wslEntry), { command: ["wsl", "-d", "Debian"] });
});

test("what a click on + does: ask by default, or open the default of a kind at once", () => {
  const local = store();
  // Nothing saved: the menu asks (S6's "Preguntar").
  assert.equal(plusMode(local, "pc-1"), "ask");
  assert.equal(plusAction(plusMode(local, "pc-1"), false), "menu");
  // A right click always shows the menu, whatever is saved.
  for (const mode of ["ask", "agent", "console"] as const) {
    setPlusMode(local, "pc-1", mode);
    assert.equal(plusAction(plusMode(local, "pc-1"), true), "menu", mode);
  }
  // The saved choice, per machine, opens that kind directly.
  setPlusMode(local, "pc-1", "agent");
  assert.equal(plusAction(plusMode(local, "pc-1"), false), "agent");
  assert.equal(plusAction(plusMode(local, "pc-2"), false), "menu", "another machine still asks");
  setPlusMode(local, "pc-1", "console");
  assert.equal(plusAction(plusMode(local, "pc-1"), false), "console");
});

test("the default of each kind is the device's choice, and the first kind otherwise", () => {
  const local = store();
  const consoles = consoleEntries(machine, distros, local, "pc-1");
  const agents = agentEntries(local, "pc-1");
  // No choice yet: the machine's first console (its own default) and gentle-shell.
  assert.equal(defaultEntry(consoles, savedDefault(local, "pc-1")).id, consoles[0].id);
  assert.equal(defaultEntry(agents, agentDefault(local, "pc-1")).id, "agent:gentle-shell");
  // This device's console default is the key Settings always wrote (`hydro.shellDefault.<machine>`), an old shell id
  // included, so a choice made before this feature still opens.
  saveDefault(local, "pc-1", "git-bash");
  assert.equal(defaultEntry(consoles, savedDefault(local, "pc-1")).id, "shell:git-bash");
  saveDefault(local, "pc-1", "shell:powershell");
  assert.equal(defaultEntry(consoles, savedDefault(local, "pc-1")).id, "shell:powershell");
  saveDefault(local, "pc-1", "wsl");
  assert.equal(defaultEntry(consoles, savedDefault(local, "pc-1")).id, "wsl:Ubuntu-24.04");
  // The agent default has its own key and never touches the console one.
  setAgentDefault(local, "pc-1", "agent:claude");
  assert.equal(agentDefault(local, "pc-1"), "agent:claude");
  assert.equal(savedDefault(local, "pc-1"), "wsl");
  assert.deepEqual([...local.data.keys()].sort(), [defaultKey("pc-1"), "hydro.agentDefault.pc-1"].sort());
  // A default the machine no longer has falls back to its first kind, not to nothing.
  assert.equal(defaultEntry(consoles, "custom:gone").id, consoles[0].id);
});

test("a custom command is named, typed, edited and removed, and can be the default", () => {
  const local = store();
  // Name and command are required, each with its own Spanish sentence.
  assert.equal(EMPTY_NAME, "El nombre no puede estar vacío");
  assert.throws(() => addCustom(local, "pc-1", { name: " ", command: "claude --plan", kind: "agent" }), /El nombre no puede estar vacío/);
  assert.throws(() => addCustom(local, "pc-1", { name: "Revisor", command: "  ", kind: "agent" }), /El comando no puede estar vacío/);
  assert.deepEqual(customEntries(local, "pc-1"), [], "a refused entry is not stored");

  const id = addCustom(local, "pc-1", { name: "Revisor", command: "claude --permission-mode plan", kind: "agent" });
  // It joins its kind's list, marked as the user's own, with the command it was given.
  const agents = agentEntries(local, "pc-1");
  const own = agents.find((e) => e.id === id);
  assert.equal(own?.label, "Revisor");
  assert.equal(own?.custom, true);
  assert.equal(own?.command, "claude --permission-mode plan");
  assert.deepEqual(startBody(local, "pc-1", own!), { command: ["claude", "--permission-mode", "plan"] });
  // A console kind custom command lands in the consoles list only.
  const cid = addCustom(local, "pc-1", { name: "Mi shell", command: "bash --norc", kind: "console" });
  assert.ok(consoleEntries(machine, distros, local, "pc-1").some((e) => e.id === cid));
  assert.ok(!agentEntries(local, "pc-1").some((e) => e.id === cid));
  assert.notEqual(cid, id);

  // Editing keeps the id and the place in the list.
  updateCustom(local, "pc-1", id, { name: "Revisor", command: "claude --plan", kind: "agent" });
  const edited = agentEntries(local, "pc-1").find((e) => e.id === id);
  assert.equal(edited?.command, "claude --plan");
  assert.deepEqual(startBody(local, "pc-1", edited!), { command: ["claude", "--plan"] });

  // Using it as the default is the kind's own default key, so the "+" opens it.
  setAgentDefault(local, "pc-1", id);
  assert.equal(defaultEntry(agentEntries(local, "pc-1"), agentDefault(local, "pc-1")).id, id);

  // Removing it takes it out of the list; the stored settings of the other machine are untouched.
  removeCustom(local, "pc-1", id);
  assert.ok(!agentEntries(local, "pc-1").some((e) => e.id === id));
  assert.deepEqual(customEntries(local, "pc-2"), []);
  // Removing it also drops the default that pointed at it, so the "+" falls back to the first agent.
  assert.equal(defaultEntry(agentEntries(local, "pc-1"), agentDefault(local, "pc-1")).id, "agent:gentle-shell");
});

test("the ¿Qué consola abrir? list: Consolas first, then Agentes, every row with its icon and its default marked", () => {
  const local = store();
  setConsoleDefault(local, "pc-1", "shell:git-bash");
  setAgentDefault(local, "pc-1", "agent:codex");
  const consoles = consoleEntries(machine, distros, local, "pc-1");
  const agents = agentEntries(local, "pc-1");
  const groups = pickerGroups(consoles, agents, consoleDefault(local, "pc-1"), agentDefault(local, "pc-1"));
  // The two groups, in that order, with every entry of Ajustes in its own order.
  assert.deepEqual(groups.map((g) => g.title), ["Consolas", "Agentes"]);
  assert.deepEqual(groups.map((g) => g.kind), ["console", "agent"]);
  assert.deepEqual(groups[0].entries.map((e) => e.id), consoles.map((e) => e.id));
  assert.deepEqual(groups[1].entries.map((e) => e.id), agents.map((e) => e.id));
  // The default of each kind is marked, and it is the row the "+" would open.
  assert.equal(groups[0].defaultId, "shell:git-bash");
  assert.equal(groups[1].defaultId, "agent:codex");
  // Without a choice, the fallbacks Ajustes shows.
  const fallback = pickerGroups(consoles, agents, null, null);
  assert.equal(fallback[0].defaultId, consoles[0].id);
  assert.equal(fallback[1].defaultId, "agent:gentle-shell");
  // Nothing in either list: no empty group, so no empty heading in the menu.
  assert.deepEqual(pickerGroups([], [], null, null), []);
  // Choosing a row starts exactly that entry.
  const chosen = groups[0].entries[4];
  assert.deepEqual(startBody(local, "pc-1", chosen), { wsl: true });
  assert.deepEqual(startBody(local, "pc-1", groups[1].entries[2]), { command: ["codex"] });
});

test("the custom commands join the picker after their kind's own, and each row's icon is its own", () => {
  const local = store();
  const mine = addCustom(local, "pc-1", { name: "Revisor", command: "claude --plan", kind: "agent" });
  const groups = pickerGroups(consoleEntries(machine, distros, local, "pc-1"), agentEntries(local, "pc-1"), null, mine);
  assert.equal(groups[1].entries.at(-1)?.id, mine, "the user's agent is last");
  assert.equal(groups[1].defaultId, mine, "and can be the marked default");
  // A console row carries the terminal, a known agent its own glyph, an unknown one the generic agent.
  assert.equal(entryIcon(groups[0].entries[0]), "i-terminal");
  assert.equal(entryIcon(groups[1].entries[1]), "a-claude");
  assert.equal(entryIcon(groups[1].entries.find((e) => e.id === mine)!), "i-agent");
});
