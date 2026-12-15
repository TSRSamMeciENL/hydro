//! Paired devices: each has its own key, stored only as a SHA-256 hash in `<state>/devices.json`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Context;
use hydro_proto::Device;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

const DEVICES_FILE: &str = "devices.json";

/// Use is written to disk at most this often per device (in memory it is always current).
const PERSIST_EVERY: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DeviceRecord {
    #[serde(flatten)]
    device: Device,
    /// Lowercase hex SHA-256 of the key.
    key_hash: String,
    /// The FCM token the device's app registered for push notifications; never listed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    push_token: Option<String>,
    /// The browsers this device subscribed to Web Push ([`crate::webpush`]); dropped with the device.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    web_push: Vec<crate::webpush::Subscription>,
}

/// What subscribing a browser came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subscribed {
    /// The device has a new browser.
    Added,
    /// The browser subscribed again (its keys renewed): its subscription was replaced.
    Replaced,
    /// The same subscription again: nothing changed.
    Unchanged,
    /// The device already has [`crate::webpush::MAX_PER_DEVICE`] browsers, or the daemon
    /// [`crate::webpush::MAX_TOTAL`] all together: nothing was stored.
    Full,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct DevicesFile {
    devices: Vec<DeviceRecord>,
}

pub struct Devices {
    path: PathBuf,
    records: Vec<DeviceRecord>,
    /// When each device's use was last written; unwritten use is saved on shutdown.
    persisted: HashMap<Uuid, Instant>,
    dirty: bool,
}

impl Devices {
    pub fn open(dir: &Path) -> anyhow::Result<Self> {
        let path = dir.join(DEVICES_FILE);
        let records = match std::fs::read(&path) {
            Ok(bytes) => {
                let file: DevicesFile =
                    serde_json::from_slice(&bytes).with_context(|| format!("parsing {}", path.display()))?;
                file.devices
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
        };
        Ok(Self { path, records, persisted: HashMap::new(), dirty: false })
    }

    /// Writes the registry atomically: a temp file next to the target, then a rename.
    fn save(&mut self) -> anyhow::Result<()> {
        let file = DevicesFile { devices: self.records.clone() };
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&file)?).with_context(|| format!("writing {}", tmp.display()))?;
        std::fs::rename(&tmp, &self.path).with_context(|| format!("replacing {}", self.path.display()))?;
        self.dirty = false;
        Ok(())
    }

    /// Saves use not yet written; for a clean shutdown.
    pub fn flush(&mut self) -> anyhow::Result<()> {
        if self.dirty {
            self.save()?;
        }
        Ok(())
    }

    pub fn get(&self, id: Uuid) -> Option<&Device> {
        self.records.iter().map(|r| &r.device).find(|d| d.id == id)
    }

    pub fn list(&self) -> Vec<Device> {
        self.records.iter().map(|r| r.device.clone()).collect()
    }

    /// Adds a device with a new random key and returns both; only the key's hash is kept.
    pub fn register(&mut self, name: &str, platform: &str) -> anyhow::Result<(Device, String)> {
        // Three v4 UUIDs: 366 bits from the OS CSPRNG, hex so it needs no URL encoding.
        let key = format!("{}{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let device = Device {
            id: Uuid::new_v4(),
            name: name.to_string(),
            platform: platform.to_string(),
            paired_at: rfc3339(SystemTime::now()),
            first_seen: None,
            last_seen: None,
            last_ip: None,
            revoked_at: None,
        };
        self.records.push(DeviceRecord { device: device.clone(), key_hash: hash_key(&key), push_token: None, web_push: Vec::new() });
        if let Err(e) = self.save() {
            self.records.pop();
            return Err(e);
        }
        Ok((device, key))
    }

    /// Renames a device; `None` when there is no such device. A failed save leaves the old name.
    pub fn rename(&mut self, id: Uuid, name: &str) -> anyhow::Result<Option<Device>> {
        let Some(idx) = self.records.iter().position(|r| r.device.id == id) else { return Ok(None) };
        let old = std::mem::replace(&mut self.records[idx].device.name, name.to_string());
        if let Err(e) = self.save() {
            self.records[idx].device.name = old;
            return Err(e);
        }
        Ok(Some(self.records[idx].device.clone()))
    }

    /// Revokes a device at `now`; its key stops authenticating and its push token is dropped. Revoking it again keeps
    /// the first time. `None` when there is no such device. A failed save leaves it unrevoked.
    pub fn revoke(&mut self, id: Uuid, now: SystemTime) -> anyhow::Result<Option<Device>> {
        let Some(idx) = self.records.iter().position(|r| r.device.id == id) else { return Ok(None) };
        if self.records[idx].device.revoked_at.is_none() {
            self.records[idx].device.revoked_at = Some(rfc3339(now));
            let push_token = self.records[idx].push_token.take();
            let web_push = std::mem::take(&mut self.records[idx].web_push);
            if let Err(e) = self.save() {
                self.records[idx].device.revoked_at = None;
                self.records[idx].push_token = push_token;
                self.records[idx].web_push = web_push;
                return Err(e);
            }
        }
        Ok(Some(self.records[idx].device.clone()))
    }

    /// Sets or (`None`) clears an unrevoked device's push token, returning whether it changed; `None` when there is no
    /// such unrevoked device. A failed save leaves the previous token.
    pub fn set_push_token(&mut self, id: Uuid, token: Option<String>) -> anyhow::Result<Option<bool>> {
        let found = self.records.iter().position(|r| r.device.id == id && r.device.revoked_at.is_none());
        let Some(idx) = found else { return Ok(None) };
        if self.records[idx].push_token == token {
            return Ok(Some(false));
        }
        let previous = std::mem::replace(&mut self.records[idx].push_token, token);
        if let Err(e) = self.save() {
            self.records[idx].push_token = previous;
            return Err(e);
        }
        Ok(Some(true))
    }

    /// Drops the device's push token if it is still `token` (FCM no longer knows it), returning the device when it did.
    pub fn drop_push_token(&mut self, id: Uuid, token: &str) -> anyhow::Result<Option<Device>> {
        let found = self.records.iter().position(|r| r.device.id == id && r.push_token.as_deref() == Some(token));
        let Some(idx) = found else { return Ok(None) };
        self.set_push_token(id, None)?;
        Ok(Some(self.records[idx].device.clone()))
    }

    /// Each unrevoked device with a push token, with the token, in pairing order.
    pub fn push_targets(&self) -> Vec<(Uuid, String)> {
        let active = self.records.iter().filter(|r| r.device.revoked_at.is_none());
        active.filter_map(|r| Some((r.device.id, r.push_token.clone()?))).collect()
    }

    /// Adds or replaces a browser's subscription for an unrevoked device, within both bounds. `None` when there is no
    /// such device. An endpoint names one browser, so the device that subscribed it last keeps it and every other
    /// device drops it: a browser that moves takes a place instead of adding one, and only a browser the daemon does
    /// not hold yet counts against [`crate::webpush::MAX_TOTAL`]. A failed save leaves every list as it was.
    pub fn add_web_push(&mut self, id: Uuid, subscription: crate::webpush::Subscription) -> anyhow::Result<Option<Subscribed>> {
        let Some(idx) = self.records.iter().position(|r| r.device.id == id && r.device.revoked_at.is_none()) else { return Ok(None) };
        // The same endpoint is the same browser: a new key set replaces the old one.
        let same = self.records[idx].web_push.iter().position(|s| s.endpoint == subscription.endpoint);
        // Another device holding this endpoint gives it up here, so the daemon's total does not grow with a move.
        let moves = self.records.iter().any(|r| r.device.id != id && r.web_push.iter().any(|s| s.endpoint == subscription.endpoint));
        let full = self.records[idx].web_push.len() >= crate::webpush::MAX_PER_DEVICE
            || (!moves && self.web_push_targets().len() >= crate::webpush::MAX_TOTAL);
        if same.is_none() && full {
            return Ok(Some(Subscribed::Full));
        }
        // What a failed save puts back: this device's list, and the endpoint wherever another device still had it.
        let previous = self.records[idx].web_push.clone();
        let mut moved: Vec<(usize, usize, crate::webpush::Subscription)> = Vec::new();
        for (other, record) in self.records.iter_mut().enumerate().filter(|(other, _)| *other != idx) {
            while let Some(slot) = record.web_push.iter().position(|s| s.endpoint == subscription.endpoint) {
                let taken = record.web_push.remove(slot);
                moved.push((other, slot, taken));
            }
        }
        let outcome = match same {
            Some(slot) if self.records[idx].web_push[slot] == subscription => Subscribed::Unchanged,
            Some(slot) => {
                self.records[idx].web_push[slot] = subscription;
                Subscribed::Replaced
            }
            None => {
                self.records[idx].web_push.push(subscription);
                Subscribed::Added
            }
        };
        if let Err(e) = self.save() {
            self.records[idx].web_push = previous;
            for (other, slot, taken) in moved.into_iter().rev() {
                self.records[other].web_push.insert(slot, taken);
            }
            return Err(e);
        }
        Ok(Some(outcome))
    }

    /// Drops one of an unrevoked device's browsers, returning whether it was there; `None` when there is no such
    /// device. A failed save leaves it in place.
    pub fn remove_web_push(&mut self, id: Uuid, endpoint: &str) -> anyhow::Result<Option<bool>> {
        let Some(idx) = self.records.iter().position(|r| r.device.id == id && r.device.revoked_at.is_none()) else { return Ok(None) };
        let Some(slot) = self.records[idx].web_push.iter().position(|s| s.endpoint == endpoint) else { return Ok(Some(false)) };
        let removed = self.records[idx].web_push.remove(slot);
        if let Err(e) = self.save() {
            self.records[idx].web_push.insert(slot, removed);
            return Err(e);
        }
        Ok(Some(true))
    }

    /// Drops the device's browser subscription if it still has that endpoint (the push service no longer knows it),
    /// returning the device when it did.
    pub fn drop_web_push(&mut self, id: Uuid, endpoint: &str) -> anyhow::Result<Option<Device>> {
        if self.remove_web_push(id, endpoint)? != Some(true) {
            return Ok(None);
        }
        Ok(self.get(id).cloned())
    }

    /// Every unrevoked device's browsers, in pairing order.
    pub fn web_push_targets(&self) -> Vec<(Uuid, crate::webpush::Subscription)> {
        let active = self.records.iter().filter(|r| r.device.revoked_at.is_none());
        active.flat_map(|r| r.web_push.iter().map(|s| (r.device.id, s.clone()))).collect()
    }

    /// The unrevoked device holding the browser `endpoint`, if any: who loses it when another device subscribes it.
    pub fn web_push_holder(&self, endpoint: &str) -> Option<Device> {
        let active = self.records.iter().filter(|r| r.device.revoked_at.is_none());
        active.filter(|r| r.web_push.iter().any(|s| s.endpoint == endpoint)).map(|r| r.device.clone()).next()
    }

    /// The unrevoked device holding the browser `endpoint` **now**, with the subscription it holds now: the keys the
    /// browser last gave it. A queued push is built from these, never from the ones the endpoint had when its send was
    /// queued, so a browser that renewed its keys or moved to another device mid-send still opens the notification. A
    /// device revoked, a browser unsubscribed or an endpoint that left gets nothing: `None`.
    pub fn web_push_current(&self, endpoint: &str) -> Option<(Uuid, crate::webpush::Subscription)> {
        let active = self.records.iter().filter(|r| r.device.revoked_at.is_none());
        active
            .filter_map(|r| r.web_push.iter().find(|s| s.endpoint == endpoint).map(|s| (r.device.id, s.clone())))
            .next()
    }

    /// The browsers a device holds now, in subscription order: what a test notification is sent to.
    pub fn web_push_of(&self, id: Uuid) -> Vec<crate::webpush::Subscription> {
        self.records
            .iter()
            .find(|r| r.device.id == id && r.device.revoked_at.is_none())
            .map(|r| r.web_push.clone())
            .unwrap_or_default()
    }

    /// The unrevoked device holding `key`, with its use recorded; `None` leaves the registry untouched.
    pub fn authenticate(&mut self, key: &str, ip: Option<String>) -> Option<Device> {
        let hash = hash_key(key);
        // Compare against every record so timing does not reveal which one matched.
        let found = self
            .records
            .iter()
            .enumerate()
            .fold(None, |found, (i, r)| if crate::auth::constant_time_eq(r.key_hash.as_bytes(), hash.as_bytes()) { Some(i) } else { found });
        let idx = found.filter(|&i| self.records[i].device.revoked_at.is_none())?;
        let now = rfc3339(SystemTime::now());
        let device = &mut self.records[idx].device;
        device.first_seen.get_or_insert_with(|| now.clone());
        device.last_seen = Some(now);
        if ip.is_some() {
            device.last_ip = ip;
        }
        let device = device.clone();
        self.dirty = true;
        let due = self.persisted.get(&device.id).is_none_or(|t| t.elapsed() >= PERSIST_EVERY);
        if due {
            match self.save() {
                Ok(()) => {
                    self.persisted.insert(device.id, Instant::now());
                }
                Err(e) => tracing::warn!("cannot record device use: {e:#}"),
            }
        }
        Some(device)
    }
}

fn hash_key(key: &str) -> String {
    Sha256::digest(key.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// UTC time as RFC 3339 with milliseconds, e.g. `2023-11-14T22:13:20.000Z`.
pub fn rfc3339(t: SystemTime) -> String {
    let ms = t.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let (secs, ms) = (ms / 1000, ms % 1000);
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    let rem = secs % 86_400;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{ms:03}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Year, month and day of a count of days since 1970-01-01 (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::rfc3339;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn formats_utc_times() {
        assert_eq!(rfc3339(UNIX_EPOCH), "1970-01-01T00:00:00.000Z");
        assert_eq!(rfc3339(UNIX_EPOCH + Duration::from_millis(1_700_000_000_123)), "2023-11-14T22:13:20.123Z");
        assert_eq!(rfc3339(UNIX_EPOCH + Duration::from_secs(951_782_400)), "2000-02-29T00:00:00.000Z");
        assert_eq!(rfc3339(UNIX_EPOCH + Duration::from_secs(1_735_689_599)), "2024-12-31T23:59:59.000Z");
    }
}
