import { test } from "node:test";
import assert from "node:assert/strict";
import { activeCount, deviceIcon, deviceRows, formatWhen, lastSeen, linkedRows, type Device } from "../src/lib/devices.ts";
import type { PairedEntry } from "../src/lib/machines.ts";

// Local times, so the expected text does not depend on the machine's time zone.
const at = (month: number, day: number, h: number, m: number) => new Date(2026, month - 1, day, h, m).toISOString();
const now = Date.parse(at(11, 21, 14, 0));
const paired = (device_id: string, url: string, name = device_id): PairedEntry => ({ url, device_id, key: `key-${device_id}`, name });
const device = (over: Partial<Device>): Device => ({
  id: "d",
  name: "Pixel 8",
  platform: "Android 15 · browser",
  paired_at: at(11, 18, 9, 10),
  first_seen: at(11, 18, 9, 12),
  last_seen: at(11, 21, 13, 58),
  last_ip: "100.101.4.22",
  revoked_at: null,
  ...over,
});

test("dates read as '18 nov, 09:12' in local time", () => {
  assert.equal(formatWhen(at(11, 18, 9, 12)), "18 nov, 09:12");
  assert.equal(formatWhen(at(1, 2, 23, 5)), "2 ene, 23:05");
  assert.equal(formatWhen(null), "Nunca");
  assert.equal(formatWhen("garbage"), "—");
});

test("last seen: now, minutes, hours, days, then the date", () => {
  assert.equal(lastSeen(at(11, 21, 13, 59), now), "Ahora");
  assert.equal(lastSeen(at(11, 21, 13, 35), now), "hace 25 min");
  assert.equal(lastSeen(at(11, 21, 11, 0), now), "hace 3 h");
  assert.equal(lastSeen(at(11, 20, 14, 0), now), "hace 1 día");
  assert.equal(lastSeen(at(11, 18, 9, 0), now), "hace 3 días");
  assert.equal(lastSeen(at(11, 1, 19, 22), now), "1 nov, 19:22");
  assert.equal(lastSeen(null, now), "Nunca");
});

test("device rows: active ones (seen in the last 5 minutes) first, idle next, revoked last", () => {
  const rows = deviceRows(
    [
      device({ id: "old", name: "Moto G", last_seen: at(11, 1, 19, 22), revoked_at: at(11, 2, 19, 30) }),
      device({ id: "tab", name: "Galaxy Tab", last_seen: at(11, 18, 9, 0), last_ip: null }),
      device({ id: "new", name: "Fresh", first_seen: null, last_seen: null, last_ip: null }),
      device({ id: "px", name: "Pixel 8" }),
    ],
    now,
  );
  assert.deepEqual(rows.map((r) => r.id), ["px", "tab", "new", "old"]);
  assert.deepEqual(rows[0], {
    id: "px",
    name: "Pixel 8",
    platform: "Android 15 · browser",
    icon: "phone",
    paired: "18 nov, 09:10",
    firstSeen: "18 nov, 09:12",
    lastSeen: "hace 2 min",
    ip: "100.101.4.22",
    tone: "active",
    status: "Activa",
    revoked: false,
  });
  assert.equal(rows[1].status, "Inactiva");
  assert.equal(rows[1].ip, "—");
  assert.deepEqual([rows[2].firstSeen, rows[2].lastSeen, rows[2].status], ["Nunca", "Nunca", "Sin usar aún"]);
  assert.deepEqual([rows[3].tone, rows[3].status, rows[3].revoked], ["revoked", "Revocada 2 nov, 19:30", true]);
  assert.equal(activeCount([device({}), device({ revoked_at: at(11, 2, 1, 1) }), device({ last_seen: null })]), 2);
});

test("a device's icon follows its platform", () => {
  assert.equal(deviceIcon("Android 14 · navegador"), "phone");
  assert.equal(deviceIcon("iOS 18.1 · browser"), "phone");
  assert.equal(deviceIcon("iPadOS · browser"), "tablet");
  assert.equal(deviceIcon("Windows · browser"), "browser");
  assert.equal(deviceIcon(""), "browser");
});

// ── the PC's "Equipos y dispositivos" (hydro-floating S7, artboard 13) ──────────────────────────────────────────

test("a paired PC is drawn as a monitor, never as the browser it once linked from", () => {
  assert.equal(deviceIcon("Windows · Hydro PC"), "pc");
  assert.equal(deviceIcon("macOS · Hydro PC"), "pc");
  assert.equal(deviceIcon("Windows · navegador"), "browser", "a plain browser session keeps its globe");
  assert.equal(deviceIcon("Ubuntu 24.04 · Hydro PC"), "pc");
  assert.equal(deviceIcon("Android 15 · app"), "phone", "a phone stays a phone");
});

test("the devices this PC opens from here are its linked machines, each with what it answered last", () => {
  const rows = linkedRows([paired("laptop", "http://100.84.12.7:7420", "Laptop Perseo")], { laptop: { state: "online" } });
  assert.deepEqual(rows, [{ id: "laptop", name: "Laptop Perseo", detail: "PC · 100.84.12.7", state: "online" }]);
  assert.deepEqual(linkedRows([], {}), []);
  assert.equal(linkedRows([paired("server", "http://100.77.30.9:7420")], {})[0].state, "checking");
  assert.equal(linkedRows([paired("server", "http://100.77.30.9:7420")], { server: { state: "revoked" } })[0].state, "revoked");
});
