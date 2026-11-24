// `ask()` for the views: mounts the dialog on first use, so neither it nor its logic is in the first load.
import { flushSync, mount } from "svelte";
import Ask from "./Ask.svelte";
import { ask as show } from "./ask";

let mounted = false;

export function ask(q: Parameters<typeof show>[0]): Promise<boolean> {
  if (!mounted) {
    mount(Ask, { target: document.body });
    // Subscribes now, before the first question is shown.
    flushSync();
    mounted = true;
  }
  return show(q);
}

// Windows or WSL for a new console: shipped in this chunk, which App already loads lazily, so it costs no first-load bytes.
export { consoleKind } from "./consoleKind";

// App's own questions, here so their text loads with the dialog.
type Question = Parameters<typeof show>[0];

export const forgetMachine = (name: string): Question => ({
  title: `Forget ${name}?`,
  message: `This phone deletes its key for it; link it again with a new code to come back. To revoke the key on ${name} too, use Settings › Devices there.`,
  confirm: "Forget",
  danger: true,
});

export const deleteSpace = (name: string, consoles: number): Question => ({
  title: `Delete space "${name}"?`,
  message: `Closes its ${consoles} console${consoles === 1 ? "" : "s"}.`,
  confirm: "Delete",
  danger: true,
});

export const disconnect: Question = {
  title: "Disconnect?",
  message: "Forgets the token on this device. You will need the URL printed by hydrod to connect again.",
  confirm: "Disconnect",
  danger: true,
};
