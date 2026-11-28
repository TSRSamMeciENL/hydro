// The desktop app's window buttons, through the window commands its capability grants (capabilities/window.json).
import type { Invoke } from "./events";

const W = "plugin:window|";

/** Minimize, maximize/restore and close (the app hides to the tray) the window the page runs in. */
export function windowControls(invoke: Invoke) {
  const isMaximized = () => invoke(W + "is_maximized").then(Boolean);
  return {
    minimize: () => invoke(W + "minimize"),
    close: () => invoke(W + "close"),
    isMaximized,
    /** The state the window ended in. */
    toggleMaximize: () => invoke(W + "toggle_maximize").then(isMaximized),
  };
}

/** The maximize button: one square to maximize, two overlapping to restore, as Windows draws them. */
export function maximizeLook(maximized: boolean): { label: string; path: string } {
  return maximized ? { label: "Restaurar", path: "M3.5 5.5h7v7h-7zM5.5 5.5v-2h7v7h-2" } : { label: "Maximizar", path: "M3.5 3.5h9v9h-9z" };
}
