// The phone's Alerts (phase 13): what the agents of every machine it watches said when they waited or finished
// (`notify` events), newest first, kept on this device. Loaded with the first alert or the Alerts screen.
export interface Alert {
  /** `CURRENT` or a paired machine's id. */
  machine: string;
  console_id: string;
  space_id: string;
  kind: string;
  title: string;
  body: string;
  /** Milliseconds since the epoch, when it arrived. */
  at: number;
}

const KEY = "hydro.alerts";
const MAX = 50;

export const addAlert = (list: readonly Alert[], a: Alert): Alert[] => [a, ...list].slice(0, MAX);

const TEXT = ["machine", "console_id", "space_id", "kind", "title", "body"] as const;
const isAlert = (v: unknown): v is Alert =>
  !!v && typeof v === "object" && TEXT.every((k) => typeof (v as Record<string, unknown>)[k] === "string") && typeof (v as Alert).at === "number";

export function loadAlerts(store: Pick<Storage, "getItem">): Alert[] {
  try {
    const list: unknown = JSON.parse(store.getItem(KEY) ?? "[]");
    return Array.isArray(list) ? list.filter(isAlert).slice(0, MAX) : [];
  } catch {
    return [];
  }
}

/** Saves a new alert and returns the list with it. */
export function recordAlert(store: Pick<Storage, "getItem" | "setItem">, a: Alert): Alert[] {
  const list = addAlert(loadAlerts(store), a);
  store.setItem(KEY, JSON.stringify(list));
  return list;
}

export function clearAlerts(store: Pick<Storage, "setItem">): void {
  store.setItem(KEY, "[]");
}
