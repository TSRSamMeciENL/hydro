// What a new console asks for (`POST /spaces/{id}/consoles`); shipped with the lazy dialog chunk (dialog.ts).
import { mount } from "svelte";
import ConsoleKind from "./ConsoleKind.svelte";
import ConsoleMenu from "./ConsoleMenu.svelte";
import ConsolePicker from "./ConsolePicker.svelte";
import NewMenu from "./NewMenu.svelte";
import { api, type CreateConsole, type Shell, type Space } from "./api";
import { savedDefault, saveDefault, type Picked } from "./consoleMenu";
import type { Entry, PickerGroup, PlusPick, Store } from "./consoleCommands";
import { consoleBody, distros } from "./wslConsole";

export type { PlusPick };

let view: { open: (name: string, cwd: string, distro: string) => Promise<"windows" | "wsl" | null> } | null = null;
let menu: { open: (items: Shell[], chosen: string | null, anchor: HTMLElement) => Promise<Picked> } | null = null;
let ask: { open: (anchor: HTMLElement | null, sheet?: boolean) => Promise<PlusPick> } | null = null;
let picker: { open: (groups: PickerGroup[], opts?: { anchor?: HTMLElement | null; sheet?: boolean }) => Promise<Entry | null> } | null = null;

/** `{}` for a plain console, `{wsl: true}` when the user picks WSL, null when they cancel the choice. */
export async function consoleKind(token: string, space: Space): Promise<CreateConsole | null> {
  return consoleBody(space, await distros(token, api), (distro) => {
    // Mounted on the first question and kept, like dialog.ts does with Ask.
    view ??= mount(ConsoleKind, { target: document.body });
    return view.open(space.name, space.cwd, distro);
  });
}

/**
 * The tab strip's "+": a console or an agent, nothing else, mounted once and kept like the console kind dialog. A
 * phone shows the same two answers as a bottom sheet (`sheet`); `null` when the person closed it without answering.
 */
export async function pickNewKind(anchor: HTMLElement | null, sheet = false): Promise<PlusPick> {
  ask ??= mount(NewMenu, { target: document.body });
  return ask.open(anchor, sheet);
}

/**
 * The full "¿Qué consola abrir?" list (Ajustes → "Consolas y agentes"): a popover under the "+" on the PC, a bottom
 * sheet on the phone. Mounted once, like the two-item menu.
 */
export async function pickEntry(groups: PickerGroup[], anchor: HTMLElement | null, sheet = false): Promise<Entry | null> {
  picker ??= mount(ConsolePicker, { target: document.body });
  return picker.open(groups, { anchor, sheet });
}

/** What a click on "+" starts: a body for the create-console route, its Spanish refusal, or nothing (closed). */
export type Started = { body: CreateConsole } | { error: string } | null;

/** Which control opened the question: a plain tap, a right click (Shift+F10, the menu key) or a phone long press. */
export interface Asked {
  rightClick?: boolean;
  longPress?: boolean;
  phone?: boolean;
}

/** The body that starts `entry`, whose own command it is; nothing when the question was closed. */
function bodyOf(m: typeof import("./consoleCommands"), store: Store, machine: string, entry: Entry | null | undefined): Started {
  if (!entry) return null;
  try {
    return { body: m.startBody(store, machine, entry) };
  } catch (e) {
    return { error: (e as Error).message };
  }
}

/**
 * What the "+" opens on this device (S6): Ajustes → "Al hacer clic en +" decides between the two-item menu and that
 * kind's default at once. A right click on the PC and a long press on the phone always ask the full list, which opens
 * exactly the entry the person chose. The command of the chosen row becomes the `CreateConsole` body consoles always
 * took; an empty one comes back as its Spanish reason, never as a request. Here, in the dialog's chunk, so the entry
 * only has to call it.
 */
export async function newConsoleBody(
  anchor: HTMLElement | null,
  { rightClick = false, longPress = false, phone = false }: Asked,
  token: string,
  call: <T>(token: string, method: string, path: string) => Promise<T>,
  machine: string,
  store: Store,
): Promise<Started> {
  const m = await import("./consoleCommands");
  /** The machine's consoles, read only when a console can be started: its own kinds and its WSL distros. */
  const consoles = async () => {
    const [shells, distroList] = await Promise.all([(await import("./consoleMenu")).machineShells(token, call), distros(token, call)]);
    return m.consoleEntries(shells, distroList, store, machine);
  };
  // A right click on the PC and a long press on the phone: every entry, with each kind's default marked.
  if (longPress || (!phone && rightClick)) {
    const groups = m.pickerGroups(await consoles(), m.agentEntries(store, machine), m.consoleDefault(store, machine), m.agentDefault(store, machine));
    return bodyOf(m, store, machine, await pickEntry(groups, anchor, phone));
  }
  // A plain click (a tap on the phone) follows Ajustes: the two-item menu, or that kind's default at once.
  const action = m.plusAction(m.plusMode(store, machine), false);
  const kind = action === "menu" ? await pickNewKind(anchor, phone) : action;
  if (!kind) return null;
  const entries = kind === "agent" ? m.agentEntries(store, machine) : await consoles();
  const saved = kind === "agent" ? m.agentDefault(store, machine) : m.consoleDefault(store, machine);
  return bodyOf(m, store, machine, m.defaultEntry(entries, saved));
}

/**
 * Right click (Shift+F10, the menu key) on the tab strip's "+": the console kinds `items` this machine can start, with
 * this device's default checked. A pick that also sets the default is remembered here, per machine.
 */
export async function pickConsoleKind(items: Shell[], machine: string, anchor: HTMLElement): Promise<Picked> {
  menu ??= mount(ConsoleMenu, { target: document.body });
  const pick = await menu.open(items, savedDefault(localStorage, machine), anchor);
  if (pick?.setDefault) saveDefault(localStorage, machine, pick.shell.id);
  return pick;
}
