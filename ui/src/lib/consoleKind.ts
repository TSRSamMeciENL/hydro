// What a new console asks for (`POST /spaces/{id}/consoles`); shipped with the lazy dialog chunk (dialog.ts).
import { mount } from "svelte";
import ConsoleKind from "./ConsoleKind.svelte";
import ConsoleMenu from "./ConsoleMenu.svelte";
import { api, type CreateConsole, type Shell, type Space } from "./api";
import { savedDefault, saveDefault, type Picked } from "./consoleMenu";
import { consoleBody, distros } from "./wslConsole";

let view: { open: (name: string, cwd: string, distro: string) => Promise<"windows" | "wsl" | null> } | null = null;
let menu: { open: (items: Shell[], chosen: string | null, anchor: HTMLElement) => Promise<Picked> } | null = null;

/** `{}` for a plain console, `{wsl: true}` when the user picks WSL, null when they cancel the choice. */
export async function consoleKind(token: string, space: Space): Promise<CreateConsole | null> {
  return consoleBody(space, await distros(token, api), (distro) => {
    // Mounted on the first question and kept, like dialog.ts does with Ask.
    view ??= mount(ConsoleKind, { target: document.body });
    return view.open(space.name, space.cwd, distro);
  });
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
