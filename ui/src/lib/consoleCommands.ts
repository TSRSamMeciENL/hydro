// Ajustes → "Consolas y agentes" (S6, artboard design/hydro-floating/11): the console and agent commands this device
// starts, their defaults, and what the tab strip's "+" does. The commands are plain text — "el comando es texto: se
// ejecuta tal cual en la carpeta del proyecto" — so this module is the one place that turns a line into the
// `CreateConsole` body the daemon already accepts (`POST /api/spaces/{id}/consoles.command`), and the one place that
// keeps the settings, in the same per-device-per-machine corner as the old "Consola predeterminada"
// (`hydro.shellDefault.<machine>`, owned by consoleMenu.ts so a choice made before this feature still opens).
//
// Nothing about an agent's state is derived here: a custom agent is a command in a console, and the daemon's process
// tree and hooks say whether it works, waits or is idle.
//
// Imports nothing at runtime, so the node tests import it straight from node.
import type { CreateConsole, Shell } from "./api";

/** The bit of `localStorage` this module uses, so a test can pass a plain object. */
export interface Store {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

/** A console or an agent: the two things the "+" offers. */
export type Kind = "console" | "agent";

/** What a plain click on "+" does (S6): `ask` shows Consola | Agente. */
export type PlusMode = "ask" | "agent" | "console";

/** What the click does right now: show the two-item menu, or open that kind's default at once. */
export type PlusAction = "menu" | Kind;

/** The two answers of the menu, and `null` when it was closed. */
export type PlusPick = Kind | null;

/** One row of the Ajustes lists, and one thing the "+" can open. */
export interface Entry {
  /** Stable per machine: `shell:<kind>`, `wsl:<distro>`, `agent:<slot>` or `custom:<n>`. */
  id: string;
  /** What the list shows: PowerShell, Símbolo del sistema, Claude Code, the user's own name. */
  label: string;
  kind: Kind;
  /** The command text this device starts: the machine's own until the user edits it. */
  command: string;
  /** The command text before any edit, so an untouched WSL row keeps the `{wsl: true}` body consoles always took. */
  initial: string;
  /** The body `initial` starts. */
  body: CreateConsole;
  /** Added in Ajustes: editable and removable in place. */
  custom?: boolean;
}

/** One command the user added in Ajustes → "Agregar comando personalizado". */
export interface Custom {
  id: string;
  name: string;
  command: string;
  kind: Kind;
}

/** What Ajustes' "Agregar comando personalizado" asks for: a name, the command text, its kind, and whether it also
 * becomes that kind's default. */
export interface CustomDraft {
  name: string;
  command: string;
  kind: Kind;
  makeDefault?: boolean;
}

/** An installed WSL distro, as `GET /api/wsl/distros` answers it (structural, so this module imports no runtime). */
export interface Distro {
  name: string;
  default: boolean;
}

/** The daemon's own refusal, word for word, so the two agree (crates/hydrod `create_console`). */
export const EMPTY_COMMAND = "El comando no puede estar vacío";
/** A custom command needs a name: it is what the list and the menu show. */
export const EMPTY_NAME = "El nombre no puede estar vacío";

/**
 * A command line as the program and its arguments: `pwsh -NoLogo` → `["pwsh", "-NoLogo"]`, and a double-quoted
 * argument (`bash -c "echo hola mundo"`) stays one argument with its spaces. Nothing typed is no program at all, never
 * an argument made of spaces.
 */
export function parseCommand(text: string): string[] {
  const out: string[] = [];
  let at = "";
  let quoted = false;
  let started = false;
  for (const ch of text) {
    if (ch === '"') {
      quoted = !quoted;
      started = true;
      continue;
    }
    if (!quoted && /\s/.test(ch)) {
      if (started) out.push(at);
      at = "";
      started = false;
      continue;
    }
    at += ch;
    started = true;
  }
  if (started) out.push(at);
  return out;
}

/** The console default's key, the very one `consoleMenu.defaultKey` writes: one device, one machine, one choice. */
const consoleDefaultKey = (machine: string) => `hydro.shellDefault.${machine}`;
/** This device's agent default: its own key, next to the console one. */
export const agentDefaultKey = (machine: string) => `hydro.agentDefault.${machine}`;
/** What a click on "+" does on this device, for this machine. */
const plusModeKey = (machine: string) => `hydro.plusMode.${machine}`;
/** The command texts the user edited, one per entry. */
const commandsKey = (machine: string) => `hydro.commands.${machine}`;
/** The commands the user added. */
const customKey = (machine: string) => `hydro.customCommands.${machine}`;

/** A JSON value kept under `key`, or `fallback` when there is none or it cannot be read. */
function json<T>(store: Store, key: string, fallback: T): T {
  const raw = store.getItem(key);
  if (!raw) return fallback;
  try {
    const value = JSON.parse(raw) as T;
    return value ?? fallback;
  } catch {
    return fallback;
  }
}

/** The Spanish labels of the machine's own kinds; an unknown one keeps the daemon's label. */
const KIND_LABELS: Record<string, string> = {
  powershell: "PowerShell",
  cmd: "Símbolo del sistema",
  "git-bash": "Git Bash",
  shell: "Shell",
};

/** The consoles Ajustes lists: the machine's own kinds (`GET /api/shells`), its WSL distros, and the user's own. */
export function consoleEntries(shells: Shell[] | null, distros: Distro[], store: Store, machine: string): Entry[] {
  const base = shells?.length ? machineConsoles(shells, distros) : todayConsoles(distros);
  const texts = json<Record<string, string>>(store, commandsKey(machine), {});
  const list: Entry[] = base.map((e) => ({ ...e, command: texts[e.id] ?? e.initial }));
  return [...list, ...customOf(store, machine, "console", texts)];
}

/** The agents Ajustes lists: Hydro's known five, then the user's own. */
export function agentEntries(store: Store, machine: string): Entry[] {
  const texts = json<Record<string, string>>(store, commandsKey(machine), {});
  const base: Entry[] = AGENTS.map(([id, label, command]) => ({
    id: `agent:${id}`,
    label,
    kind: "agent",
    command,
    initial: command,
    body: { command: parseCommand(command) },
  }));
  return [...base.map((e) => ({ ...e, command: texts[e.id] ?? e.initial })), ...customOf(store, machine, "agent", texts)];
}

/** Hydro's known agents: the design's five, `gentle-shell` first (it is what this user runs). */
const AGENTS: [string, string, string][] = [
  ["gentle-shell", "gentle-shell", "gentle-shell"],
  ["claude", "Claude Code", "claude"],
  ["codex", "Codex", "codex"],
  ["opencode", "OpenCode", "opencode"],
  ["gemini", "Gemini CLI", "gemini"],
];

/**
 * The consoles of a machine that answers `GET /api/shells`: its own kinds in its own order, each with the command it
 * starts, and one row per installed WSL distro (`wsl -d <distro>`). Only the daemon's default distro keeps the
 * `{wsl: true}` body, since that is the one the daemon starts without `-d`.
 */
function machineConsoles(shells: Shell[], distros: Distro[]): Entry[] {
  const out: Entry[] = [];
  for (const shell of shells) {
    if (shell.wsl) {
      const list = distros.length ? distros : [{ name: distroOf(shell.label), default: true }];
      for (const distro of list) {
        const command = `wsl -d ${distro.name}`;
        out.push({
          id: `wsl:${distro.name}`,
          label: `${distro.name} (WSL)`,
          kind: "console",
          command,
          initial: command,
          body: distro.default ? { wsl: true } : { command: parseCommand(command) },
        });
      }
      continue;
    }
    const command = (shell.command ?? []).join(" ");
    out.push({
      id: `shell:${shell.id}`,
      label: KIND_LABELS[shell.id] ?? shell.label,
      kind: "console",
      command,
      initial: command,
      body: command ? { command: parseCommand(command) } : {},
    });
  }
  return out;
}

/** `Ubuntu-24.04 (WSL)` → `Ubuntu-24.04`: the distro of a daemon that lists one WSL kind and no distros. */
function distroOf(label: string): string {
  return label.replace(/\s*\(WSL\)\s*$/i, "").trim() || "WSL";
}

/**
 * The consoles of a daemon without `GET /api/shells` (one older than the route): the design's own list, and the
 * distros it can read from `GET /api/wsl/distros`.
 */
function todayConsoles(distros: Distro[]): Entry[] {
  const list: [string, string, string][] = [
    ["shell:powershell", "PowerShell", "pwsh -NoLogo"],
    ["shell:cmd", "Símbolo del sistema", "cmd"],
    ["shell:git-bash", "Git Bash", "bash --login"],
  ];
  const out: Entry[] = list.map(([id, label, command]) => ({
    id,
    label,
    kind: "console",
    command,
    initial: command,
    body: { command: parseCommand(command) },
  }));
  for (const distro of distros) {
    const command = `wsl -d ${distro.name}`;
    out.push({
      id: `wsl:${distro.name}`,
      label: `${distro.name} (WSL)`,
      kind: "console",
      command,
      initial: command,
      body: distro.default ? { wsl: true } : { command: parseCommand(command) },
    });
  }
  return out;
}

/** The user's own commands of one kind, as list rows. */
function customOf(store: Store, machine: string, kind: Kind, texts: Record<string, string>): Entry[] {
  return customEntries(store, machine)
    .filter((c) => c.kind === kind)
    .map((c) => ({
      id: c.id,
      label: c.name,
      kind: c.kind,
      command: texts[c.id] ?? c.command,
      initial: c.command,
      body: { command: parseCommand(texts[c.id] ?? c.command) },
      custom: true,
    }));
}

/** The commands the user added on this device, for this machine. */
export function customEntries(store: Store, machine: string): Custom[] {
  const list = json<Custom[]>(store, customKey(machine), []);
  return Array.isArray(list) ? list.filter((c) => c && typeof c.id === "string" && typeof c.command === "string") : [];
}

/** The command text `entry` starts on this device right now. */
export function commandOf(store: Store, machine: string, entry: Entry): string {
  return json<Record<string, string>>(store, commandsKey(machine), {})[entry.id] ?? entry.command;
}

/**
 * The body that starts `entry`: untouched, the body it came with (a `{wsl: true}` console stays one); edited, exactly
 * what the text says. Nothing typed is refused in Spanish before a console is asked for.
 */
export function startBody(store: Store, machine: string, entry: Entry): CreateConsole {
  const text = commandOf(store, machine, entry);
  const command = parseCommand(text);
  if (!command.length) throw new Error(EMPTY_COMMAND);
  if (text.trim() === entry.initial.trim()) return entry.body;
  return { command };
}

/** Remembers an edited command text, per device and machine; an unchanged one forgets the edit. */
export function setCommand(store: Store, machine: string, entry: Entry, text: string): void {
  const key = commandsKey(machine);
  const texts = json<Record<string, string>>(store, key, {});
  if (text.trim() === entry.initial.trim()) delete texts[entry.id];
  else texts[entry.id] = text;
  if (Object.keys(texts).length) store.setItem(key, JSON.stringify(texts));
  else store.removeItem(key);
}

/** What a click on "+" does on this device: "Preguntar" until the user chooses otherwise. */
export function plusMode(store: Store, machine: string): PlusMode {
  const saved = store.getItem(plusModeKey(machine));
  return saved === "agent" || saved === "console" ? saved : "ask";
}

/** Stores the "Al hacer clic en +" choice; "ask" is the default, so it forgets the key. */
export function setPlusMode(store: Store, machine: string, mode: PlusMode): void {
  if (mode === "ask") store.removeItem(plusModeKey(machine));
  else store.setItem(plusModeKey(machine), mode);
}

/** The action a click takes: a right click always shows the menu, and so does "Preguntar". */
export function plusAction(mode: PlusMode, rightClick: boolean): PlusAction {
  return rightClick || mode === "ask" ? "menu" : mode;
}

/** This device's default agent for `machine`, or `null` when it never chose one. */
export function agentDefault(store: Store, machine: string): string | null {
  const id = store.getItem(agentDefaultKey(machine));
  return id && id.trim() ? id : null;
}

/** Remembers the default agent, or forgets it with `null` back to the first one. */
export function setAgentDefault(store: Store, machine: string, id: string | null): void {
  if (id) store.setItem(agentDefaultKey(machine), id);
  else store.removeItem(agentDefaultKey(machine));
}

/** This device's default console for `machine`, or `null` when it never chose one. */
export function consoleDefault(store: Store, machine: string): string | null {
  const id = store.getItem(consoleDefaultKey(machine));
  return id && id.trim() ? id : null;
}

/** Remembers the default console in the key Settings always wrote. */
export function setConsoleDefault(store: Store, machine: string, id: string | null): void {
  if (id) store.setItem(consoleDefaultKey(machine), id);
  else store.removeItem(consoleDefaultKey(machine));
}

/**
 * The row a kind opens: the device's default while the machine still offers it, and otherwise the first row — the
 * machine's own default console, or gentle-shell. A default saved before this feature (`git-bash`, `wsl`) still names
 * its row.
 */
export function defaultEntry(entries: Entry[], saved: string | null): Entry {
  const found = saved ? entries.find((e) => e.id === saved || e.id === `shell:${saved}`) : undefined;
  // A console default saved before this feature carries the daemon's own kind (`wsl`), not a row id: the row that kind
  // starts is the daemon's default distro, which is the one keeping the `{wsl: true}` body.
  const distro = saved === "wsl" ? (entries.find((e) => e.body.wsl) ?? entries.find((e) => e.id.startsWith("wsl:"))) : undefined;
  return found ?? distro ?? entries[0];
}

/** Adds a command the user typed: its name and command are required, and its id names it from then on. */
export function addCustom(store: Store, machine: string, input: CustomDraft): string {
  const name = input.name.trim();
  if (!name) throw new Error(EMPTY_NAME);
  if (!parseCommand(input.command).length) throw new Error(EMPTY_COMMAND);
  const list = customEntries(store, machine);
  const taken = new Set(list.map((c) => c.id));
  let n = 1;
  while (taken.has(`custom:${n}`)) n++;
  const entry: Custom = { id: `custom:${n}`, name, command: input.command.trim(), kind: input.kind };
  store.setItem(customKey(machine), JSON.stringify([...list, entry]));
  return entry.id;
}

/** Changes one of the user's own commands; its id and its place in the list stay. */
export function updateCustom(store: Store, machine: string, id: string, input: CustomDraft): void {
  const name = input.name.trim();
  if (!name) throw new Error(EMPTY_NAME);
  if (!parseCommand(input.command).length) throw new Error(EMPTY_COMMAND);
  const list = customEntries(store, machine);
  const at = list.findIndex((c) => c.id === id);
  if (at < 0) return;
  list[at] = { id, name, command: input.command.trim(), kind: input.kind };
  store.setItem(customKey(machine), JSON.stringify(list));
}

/** Removes one of the user's own commands, and any default that pointed at it. */
export function removeCustom(store: Store, machine: string, id: string): void {
  const list = customEntries(store, machine).filter((c) => c.id !== id);
  if (list.length) store.setItem(customKey(machine), JSON.stringify(list));
  else store.removeItem(customKey(machine));
  const key = commandsKey(machine);
  const texts = json<Record<string, string>>(store, key, {});
  if (id in texts) {
    delete texts[id];
    if (Object.keys(texts).length) store.setItem(key, JSON.stringify(texts));
    else store.removeItem(key);
  }
  if (consoleDefault(store, machine) === id) setConsoleDefault(store, machine, null);
  if (agentDefault(store, machine) === id) setAgentDefault(store, machine, null);
}

/** The id of a kind's default: what the "+" opens, for the list's checked row and App to agree on. */
export function defaultId(entries: Entry[], saved: string | null): string {
  return defaultEntry(entries, saved).id;
}

/** One group of the "¿Qué consola abrir?" list: its Spanish heading, its rows and the id of its default. */
export interface PickerGroup {
  title: string;
  kind: Kind;
  entries: Entry[];
  /** The row the kind's own default opens, so the list can mark it without rebuilding the rule. */
  defaultId: string;
}

/**
 * The full list behind a right click on "+" (and a long press on the phone): every entry Ajustes → "Consolas y
 * agentes" lists, Consolas first and Agentes after, each group with its default marked. A group with no rows is left
 * out, so the menu never draws an empty heading.
 */
export function pickerGroups(consoles: Entry[], agents: Entry[], consoleSaved: string | null, agentSaved: string | null): PickerGroup[] {
  const groups: PickerGroup[] = [];
  if (consoles.length) groups.push({ title: "Consolas", kind: "console", entries: consoles, defaultId: defaultId(consoles, consoleSaved) });
  if (agents.length) groups.push({ title: "Agentes", kind: "agent", entries: agents, defaultId: defaultId(agents, agentSaved) });
  return groups;
}

/** The agent slots Hydro knows a glyph for, by the row id Ajustes gives them (`icons.ts`' `agentIcon`, by name). */
const AGENT_ICONS: Record<string, string> = {
  "agent:gentle-shell": "a-pi",
  "agent:claude": "a-claude",
  "agent:codex": "a-codex",
  "agent:opencode": "a-opencode",
  "agent:gemini": "a-gemini",
};

/** A row's sprite symbol: the terminal for a console, its own glyph for a known agent, the generic one otherwise. */
export function entryIcon(entry: Entry): string {
  return entry.kind === "console" ? "i-terminal" : (AGENT_ICONS[entry.id] ?? "i-agent");
}
