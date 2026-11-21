//! Brute-force guard: too many failed authentications or pairing attempts lock an IP out for a while.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::time::{Duration, Instant};

/// Failures from one IP within `WINDOW` that lock it.
pub const MAX_FAILURES: usize = 10;
pub const WINDOW: Duration = Duration::from_secs(5 * 60);
pub const LOCKOUT: Duration = Duration::from_secs(5 * 60);

#[derive(Default)]
struct Entry {
    /// Failures in the last `WINDOW`, oldest first.
    failures: VecDeque<Instant>,
    locked_until: Option<Instant>,
}

#[derive(Default)]
pub struct Limiter {
    ips: HashMap<IpAddr, Entry>,
}

impl Limiter {
    pub fn is_locked(&self, ip: IpAddr, now: Instant) -> bool {
        self.ips.get(&ip).and_then(|e| e.locked_until).is_some_and(|until| now < until)
    }

    /// Records a failure; true when it locked the IP (once per lockout).
    pub fn fail(&mut self, ip: IpAddr, now: Instant) -> bool {
        // Forget IPs with nothing recent so the table does not grow without bound.
        self.ips.retain(|_, e| {
            e.failures.retain(|&t| now.duration_since(t) < WINDOW);
            !e.failures.is_empty() || e.locked_until.is_some_and(|until| now < until)
        });
        let entry = self.ips.entry(ip).or_default();
        entry.failures.push_back(now);
        if entry.failures.len() < MAX_FAILURES {
            return false;
        }
        entry.failures.clear();
        entry.locked_until = Some(now + LOCKOUT);
        true
    }
}
