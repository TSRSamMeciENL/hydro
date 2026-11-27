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
  title: `¿Olvidar ${name}?`,
  message: `Este teléfono borra su clave; vuelve a vincularlo con un código nuevo para regresar. Para revocar también la clave en ${name}, usa Ajustes › Dispositivos allí.`,
  confirm: "Olvidar",
  danger: true,
});

export const deleteSpace = (name: string, consoles: number): Question => ({
  title: `¿Eliminar el proyecto "${name}"?`,
  message: `Cierra su${consoles === 1 ? "" : "s"} ${consoles} consola${consoles === 1 ? "" : "s"}.`,
  confirm: "Eliminar",
  danger: true,
});

export const disconnect: Question = {
  title: "¿Desconectar?",
  message: "Olvida el token en este dispositivo. Necesitarás la URL que imprime hydrod para volver a conectar.",
  confirm: "Desconectar",
  danger: true,
};
