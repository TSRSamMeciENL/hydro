// The desktop's linked devices (design/hydro-material/05-desktop-devices.html), as `GET /api/devices` lists them.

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
  icon: "phone" | "tablet" | "browser";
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

export function deviceIcon(platform: string): DeviceRow["icon"] {
  if (/ipad|tablet/i.test(platform)) return "tablet";
  return /android|ios|iphone/i.test(platform) ? "phone" : "browser";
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
