// What a new console asks for (`POST /spaces/{id}/consoles`); shipped with the lazy dialog chunk (dialog.ts).
import { mount } from "svelte";
import ConsoleKind from "./ConsoleKind.svelte";
import ConsoleMenu from "./ConsoleMenu.svelte";
import NewMenu from "./NewMenu.svelte";
import { api, type CreateConsole, type Shell, type Space } from "./api";
import { savedDefault, saveDefault, type Picked } from "./consoleMenu";
import type { PlusPick, Store } from "./consoleCommands";
import { consoleBody, distros } from "./wslConsole";

export type { PlusPick };

let view: { open: (name: string, cwd: string, distro: string) => Promise<"windows" | "wsl" | null> } | null = null;
let menu: { open: (items: Shell[], chosen: string | null, anchor: HTMLElement) => Promise<Picked> } | null = null;
let ask: { open: (anchor: HTMLElement) => Promise<PlusPick> } | null = null;

/** `{}` for a plain console, `{wsl: true}` when the user picks WSL, null when they cancel the choice. */
export async function consoleKind(token: string, space: Space): Promise<CreateConsole | null> {
  return consoleBody(space, await distros(token, api), (distro) => {
    // Mounted on the first question and kept, like dialog.ts does with Ask.
    view ??= mount(ConsoleKind, { target: document.body });
    return view.open(space.name, space.cwd, distro);
  });
}

/**
 * The tab strip's "+" (S6, artboard 10): a console or an agent, nothing else, mounted once and kept like the console
 * kind dialog. `null` when the person closed it without answering.
 */
export async function pickNewKind(anchor: HTMLElement): Promise<PlusPick> {
  ask ??= mount(NewMenu, { target: document.body });
  return ask.open(anchor);
}

/** What a click on "+" starts: a body for the create-console route, its Spanish refusal, or nothing (closed). */
export type Started = { body: CreateConsole } | { error: string } | null;

/**
 * What the "+" opens on this device (S6): Ajustes → "Al hacer clic en +" decides between the two-item menu and that
 * kind's default at once, and `rightClick` always asks. The command of the chosen row becomes the `CreateConsole`
 * body consoles always took; an empty one comes back as its Spanish reason, never as a request. Here, in the dialog's
 * chunk, so the entry only has to call it.
 */
export async function newConsoleBody(
  anchor: HTMLElement,
  rightClick: boolean,
  token: string,
  call: <T>(token: string, method: string, path: string) => Promise<T>,
  machine: string,
  store: Store,
): Promise<Started> {
  const m = await import("./consoleCommands");
  const action = m.plusAction(m.plusMode(store, machine), rightClick);
  const kind = action === "menu" ? await pickNewKind(anchor) : action;
  if (!kind) return null;
  const entries =
    kind === "agent"
      ? m.agentEntries(store, machine)
      : m.consoleEntries(await (await import("./consoleMenu")).machineShells(token, call), await distros(token, call), store, machine);
  const saved = kind === "agent" ? m.agentDefault(store, machine) : m.consoleDefault(store, machine);
  try {
    return { body: m.startBody(store, machine, m.defaultEntry(entries, saved)) };
  } catch (e) {
    return { error: (e as Error).message };
  }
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
