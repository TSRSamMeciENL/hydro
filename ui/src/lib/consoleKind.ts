// What a new console asks for (`POST /spaces/{id}/consoles`); shipped with the lazy dialog chunk (dialog.ts).
import { mount } from "svelte";
import ConsoleKind from "./ConsoleKind.svelte";
import { api, type CreateConsole, type Space } from "./api";
import { consoleBody, distros } from "./wslConsole";

let view: { open: (name: string, cwd: string, distro: string) => Promise<"windows" | "wsl" | null> } | null = null;

/** `{}` for a plain console, `{wsl: true}` when the user picks WSL, null when they cancel the choice. */
export async function consoleKind(token: string, space: Space): Promise<CreateConsole | null> {
  return consoleBody(space, await distros(token, api), (distro) => {
    // Mounted on the first question and kept, like dialog.ts does with Ask.
    view ??= mount(ConsoleKind, { target: document.body });
    return view.open(space.name, space.cwd, distro);
  });
}
