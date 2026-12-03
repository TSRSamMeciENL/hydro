// The phone's paired machines: asking them how they are, linking and forgetting them; loaded on first use.
import type { Space } from "./api";
import type { MachineInfo, MachineState, PairedEntry } from "./machines";

/** Asks a paired machine about itself with its own key (Bearer header, never in the URL, no cookies). */
export async function probeMachine(fetcher: typeof fetch, entry: PairedEntry): Promise<{ state: MachineState; info: MachineInfo | null }> {
  try {
    const res = await fetcher(`${entry.url}/api/machine`, { headers: { Authorization: `Bearer ${entry.key}` }, credentials: "omit" });
    if (res.status === 401 || res.status === 403) return { state: "revoked", info: null };
    if (!res.ok) return { state: "offline", info: null };
    return { state: "online", info: (await res.json()) as MachineInfo };
  } catch {
    return { state: "offline", info: null };
  }
}


/** Each paired machine's state, what it reports and, while it is online, its spaces (`spacesOf` its key). */
export function probeAll(list: readonly PairedEntry[], spacesOf: (key: string) => Promise<Space[] | null>) {
  return Promise.all(
    list.map(async (e) => {
      const p = await probeMachine((input, init) => fetch(input, init), e);
      return [e.device_id, { ...p, spaces: p.state === "online" ? await spacesOf(e.key) : null }] as const;
    }),
  );
}

/** What the phone says when a paired machine stops accepting its key. */
export const revokedText = (name = "Ese equipo") => `${name} ya no acepta la clave de este dispositivo (revocada). Vuelve a vincularlo o olvídalo.`;

/** Adds a linked machine; linking the same address again replaces its old entry (and key) in place. */
export function addPaired(list: readonly PairedEntry[], entry: PairedEntry): PairedEntry[] {
  const at = list.findIndex((e) => e.url === entry.url);
  return at < 0 ? [...list, entry] : list.map((e, i) => (i === at ? entry : e));
}

/** Forgets a machine and its key. */
export function removePaired(list: readonly PairedEntry[], id: string): PairedEntry[] {
  return list.filter((e) => e.device_id !== id);
}
