import { test } from "node:test";
import assert from "node:assert/strict";
import { activeCount, deviceIcon, deviceRows, formatWhen, lastSeen, type Device } from "../src/lib/devices.ts";

// Local times, so the expected text does not depend on the machine's time zone.
const at = (month: number, day: number, h: number, m: number) => new Date(2026, month - 1, day, h, m).toISOString();
const now = Date.parse(at(11, 21, 14, 0));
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

test("dates read as 'Nov 18, 09:12' in local time", () => {
  assert.equal(formatWhen(at(11, 18, 9, 12)), "Nov 18, 09:12");
  assert.equal(formatWhen(at(1, 2, 23, 5)), "Jan 2, 23:05");
  assert.equal(formatWhen(null), "Never");
  assert.equal(formatWhen("garbage"), "—");
});

test("last seen: now, minutes, hours, days, then the date", () => {
  assert.equal(lastSeen(at(11, 21, 13, 59), now), "Now");
  assert.equal(lastSeen(at(11, 21, 13, 35), now), "25 min ago");
  assert.equal(lastSeen(at(11, 21, 11, 0), now), "3 h ago");
  assert.equal(lastSeen(at(11, 20, 14, 0), now), "1 day ago");
  assert.equal(lastSeen(at(11, 18, 9, 0), now), "3 days ago");
  assert.equal(lastSeen(at(11, 1, 19, 22), now), "Nov 1, 19:22");
  assert.equal(lastSeen(null, now), "Never");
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
    paired: "Nov 18, 09:10",
    firstSeen: "Nov 18, 09:12",
    lastSeen: "2 min ago",
    ip: "100.101.4.22",
    tone: "active",
    status: "Active",
    revoked: false,
  });
  assert.equal(rows[1].status, "Idle");
  assert.equal(rows[1].ip, "—");
  assert.deepEqual([rows[2].firstSeen, rows[2].lastSeen, rows[2].status], ["Never", "Never", "Not used yet"]);
  assert.deepEqual([rows[3].tone, rows[3].status, rows[3].revoked], ["revoked", "Revoked Nov 2, 19:30", true]);
  assert.equal(activeCount([device({}), device({ revoked_at: at(11, 2, 1, 1) }), device({ last_seen: null })]), 2);
});

test("a device's icon follows its platform", () => {
  assert.equal(deviceIcon("Android 14 · browser"), "phone");
  assert.equal(deviceIcon("iOS 18.1 · browser"), "phone");
  assert.equal(deviceIcon("iPadOS · browser"), "tablet");
  assert.equal(deviceIcon("Windows · browser"), "browser");
  assert.equal(deviceIcon(""), "browser");
});
