// The desktop's linked devices (design/hydro-material/05-desktop-devices.html), as `GET /api/devices` lists them, the
// machine menu's rows and the machines this PC opens from here (hydro-floating S7). The words and icons of a machine
// (En línea, a monitor, its address) stay in machines.ts, which the components read: this module only says which
// machine and in what state, so it keeps working without loading the components' display helpers.
import type { Machine, MachineState, PairedEntry } from "./machines";
import type { Space } from "./api";

export interface Device {
  id: string;
  name: string;
  platform: string;
  paired_at: string;
  first_seen: string | null;
  last_seen: string | null;
  last_ip: string | null;
  revoked_at: string | null;
}

export interface DeviceRow {
  id: string;
  name: string;
  platform: string;
  icon: "phone" | "tablet" | "browser" | "pc";
  paired: string;
  firstSeen: string;
  lastSeen: string;
  ip: string;
  tone: "active" | "idle" | "revoked";
  status: string;
  revoked: boolean;
}

const MONTHS = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];
/** Seen this recently, a device counts as active. */
const ACTIVE_MS = 5 * 60_000;

/** "18 nov, 09:12" in local time; "Nunca" when there is no date. */
export function formatWhen(iso: string | null): string {
  if (!iso) return "Nunca";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "—";
  const two = (n: number) => String(n).padStart(2, "0");
  return `${d.getDate()} ${MONTHS[d.getMonth()]}, ${two(d.getHours())}:${two(d.getMinutes())}`;
}

/** "Ahora", "hace 25 min", "hace 3 h", "hace 3 días", then the date. */
export function lastSeen(iso: string | null, now: number): string {
  if (!iso) return "Nunca";
  const s = (now - Date.parse(iso)) / 1000;
  if (!Number.isFinite(s)) return "—";
  if (s < 120) return "Ahora";
  if (s < 3600) return `hace ${Math.floor(s / 60)} min`;
  if (s < 86400) return `hace ${Math.floor(s / 3600)} h`;
  const days = Math.floor(s / 86400);
  if (days < 7) return `hace ${days} día${days === 1 ? "" : "s"}`;
  return formatWhen(iso);
}

/** A paired PC is a monitor, not the globe a browser session gets: its platform says "Hydro PC" (`pairing.ts`
 *  `pcLabel`). A phone or tablet is read first, as the daemon reads its platform for the Explorer. */
export function deviceIcon(platform: string): DeviceRow["icon"] {
  if (/ipad|tablet/i.test(platform)) return "tablet";
  if (/android|ios|iphone/i.test(platform)) return "phone";
  return /hydro pc/i.test(platform) ? "pc" : "browser";
}

/** The table rows: active devices first, then idle ones by last use, revoked ones last. */
export function deviceRows(devices: readonly Device[], now: number): DeviceRow[] {
  const used = (d: Device) => (d.last_seen ? Date.parse(d.last_seen) : 0);
  const rank = (d: Device) => (d.revoked_at ? 2 : now - used(d) < ACTIVE_MS ? 0 : 1);
  return [...devices]
    .sort((a, b) => rank(a) - rank(b) || used(b) - used(a))
    .map((d) => {
      const tone = (["active", "idle", "revoked"] as const)[rank(d)];
      const status = d.revoked_at ? `Revocada ${formatWhen(d.revoked_at)}` : tone === "active" ? "Activa" : d.last_seen ? "Inactiva" : "Sin usar aún";
      return {
        id: d.id,
        name: d.name,
        platform: d.platform,
        icon: deviceIcon(d.platform),
        paired: formatWhen(d.paired_at),
        firstSeen: formatWhen(d.first_seen),
        lastSeen: lastSeen(d.last_seen, now),
        ip: d.last_ip ?? "—",
        tone,
        status,
        revoked: !!d.revoked_at,
      };
    });
}

/** Devices whose key still works. */
export function activeCount(devices: readonly Device[]): number {
  return devices.filter((d) => !d.revoked_at).length;
}

/** "Windows 11 · 100.125.66.87": the OS when known and the address. */
export function machineDetail(m: Pick<Machine, "os" | "url">): string {
  let host = m.url;
  try {
    host = new URL(m.url).hostname;
  } catch {}
  return [m.os, host].filter(Boolean).join(" · ");
}

/** Linux boxes look like servers in artboard 03; everything else gets the terminal. */
export function machineIcon(m: Pick<Machine, "os">): string {
  return /linux|ubuntu|debian|fedora|arch|alpine/i.test(m.os ?? "") ? "i-cpu" : "i-terminal";
}

/** A row of the desktop's machine menu (hydro-floating S7, artboard 12): the machine, what it answered last and how
 *  many agents there wait for you. */
export interface SwitchRow {
  machine: Machine;
  state: MachineState;
  waiting: number;
  /** The machine the page is working in. */
  active: boolean;
}

/** One row per machine: this one follows the last request, a linked one its own probe; waiting counts waiters. */
export function switchRows(
  machines: readonly Machine[],
  probes: Record<string, { state: MachineState; spaces: Space[] | null }>,
  active: string,
  reachable: boolean,
  currentSpaces: readonly Space[],
): SwitchRow[] {
  return machines.map((m) => {
    const probe = m.current ? null : probes[m.id];
    const state: MachineState = m.current ? (reachable ? "online" : "offline") : (probe ? probe.state : "checking");
    const spaces = m.current ? currentSpaces : (probe && probe.spaces ? probe.spaces : []);
    return { machine: m, state, waiting: spaces.flatMap((s) => s.consoles).filter((c) => c.agent?.state === "waiting").length, active: m.id === active };
  });
}

/** A machine this PC opens from here, as Ajustes lists it (artboard 13): where it is and what it last answered. */
export interface LinkedRow {
  id: string;
  name: string;
  detail: string;
  state: MachineState;
}

export function linkedRows(entries: readonly PairedEntry[], states: Record<string, { state: MachineState }>): LinkedRow[] {
  return entries.map((e) => {
    let host = e.url;
    try {
      host = new URL(e.url).hostname;
    } catch {}
    return { id: e.device_id, name: e.name, detail: `PC · ${host}`, state: states[e.device_id]?.state ?? "checking" };
  });
}
