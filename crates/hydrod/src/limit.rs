//! Brute-force guard: too many failed authentications or pairing attempts lock a peer out for a while.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use crate::auth::Peer;

/// Failures from one peer within `WINDOW` that lock it.
pub const MAX_FAILURES: usize = 10;
/// Failures from every request `tailscale serve` proxied, whatever account each names, that lock the proxy: one
/// account's guesses are capped on their own, and this keeps a rotation of identities from spreading an attack thin.
pub const PROXIED_FAILURES: usize = 50;
pub const WINDOW: Duration = Duration::from_secs(5 * 60);
pub const LOCKOUT: Duration = Duration::from_secs(5 * 60);

#[derive(Default)]
struct Entry {
    /// Failures in the last `WINDOW`, oldest first.
    failures: VecDeque<Instant>,
    locked_until: Option<Instant>,
}

impl Entry {
    /// Records a failure; true when it locked (once per lockout).
    fn fail(&mut self, now: Instant, max: usize) -> bool {
        self.failures.push_back(now);
        if self.failures.len() < max {
            return false;
        }
        self.failures.clear();
        self.locked_until = Some(now + LOCKOUT);
        true
    }

    fn prune(&mut self, now: Instant) {
        self.failures.retain(|&t| now.duration_since(t) < WINDOW);
    }

    fn is_locked(&self, now: Instant) -> bool {
        self.locked_until.is_some_and(|until| now < until)
    }
}

#[derive(Default)]
pub struct Limiter {
    peers: HashMap<Peer, Entry>,
    /// Every failure a request proxied by `tailscale serve` counted, across identities.
    proxied: Entry,
}

impl Limiter {
    pub fn is_locked(&self, peer: &Peer, now: Instant) -> bool {
        self.peers.get(peer).is_some_and(|e| e.is_locked(now))
    }

    /// Whether a rotation of proxied identities already exhausted the guesses a proxy may spend.
    pub fn proxied_locked(&self, now: Instant) -> bool {
        self.proxied.is_locked(now)
    }

    /// Records a failure; true when it locked the peer (once per lockout).
    pub fn fail(&mut self, peer: &Peer, now: Instant) -> bool {
        // Forget peers with nothing recent so the table does not grow without bound.
        self.peers.retain(|_, e| {
            e.prune(now);
            !e.failures.is_empty() || e.is_locked(now)
        });
        self.peers.entry(peer.clone()).or_default().fail(now, MAX_FAILURES)
    }

    /// Records a failure from a proxied request against the proxy's own budget; true when it locked (once per lockout).
    pub fn fail_proxied(&mut self, now: Instant) -> bool {
        self.proxied.prune(now);
        self.proxied.fail(now, PROXIED_FAILURES)
    }
}
