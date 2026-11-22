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
