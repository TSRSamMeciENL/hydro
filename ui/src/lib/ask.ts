/** In-app decisions instead of the browser's `confirm()`: `await ask({...})` is true only when the user confirms. */
export interface Asked {
  title: string;
  message: string;
  /** The confirm button's label. */
  confirm: string;
  /** Destructive actions get a danger-styled confirm button. */
  danger: boolean;
}

let open: { question: Asked; resolve: (ok: boolean) => void } | null = null;
const listeners = new Set<(q: Asked | null) => void>();
const show = (q: Asked | null) => listeners.forEach((l) => l(q));

export function ask(q: { title: string; message: string; confirm?: string; danger?: boolean }): Promise<boolean> {
  // One dialog at a time: a newer question cancels the one still open.
  open?.resolve(false);
  const question: Asked = { title: q.title, message: q.message, confirm: q.confirm ?? "Aceptar", danger: q.danger ?? false };
  return new Promise((resolve) => {
    open = { question, resolve };
    show(question);
  });
}

export function answer(ok: boolean) {
  const o = open;
  if (!o) return;
  open = null;
  show(null);
  o.resolve(ok);
}

/** Escape cancels and Enter confirms; null for keys the dialog leaves alone. */
export const keyAnswer = (key: string): boolean | null => (key === "Escape" ? false : key === "Enter" ? true : null);

/** Calls `fn` with each question shown, and null when it closes; returns the unsubscribe. */
export function onAsk(fn: (q: Asked | null) => void): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}
