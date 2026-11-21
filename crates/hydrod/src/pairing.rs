//! Single-use pairing codes: the owner shows one as a QR code and a new device trades it for its own key.

use std::time::{Duration, Instant};

use uuid::Uuid;

/// How long a code can be used.
pub const CODE_TTL: Duration = Duration::from_secs(5 * 60);

/// Uppercase letters and digits without the look-alikes 0/O and 1/I; 32 symbols, so 5 random bits pick one.
const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

struct Pending {
    code: String,
    expires: Instant,
}

/// At most one code is open: a new one replaces the previous.
#[derive(Default)]
pub struct Pairing {
    pending: Option<Pending>,
}

impl Pairing {
    /// Opens a new code valid until `now + CODE_TTL`; the previous one stops working.
    pub fn create(&mut self, now: Instant) -> String {
        let code = new_code();
        self.pending = Some(Pending { code: code.clone(), expires: now + CODE_TTL });
        code
    }

    /// Uses up the open code when `given` is it and it has not expired, returning its expiry; anything else
    /// leaves it open.
    pub fn take(&mut self, given: &str, now: Instant) -> Option<Instant> {
        let valid = self
            .pending
            .as_ref()
            .is_some_and(|p| now < p.expires && crate::auth::constant_time_eq(p.code.as_bytes(), given.as_bytes()));
        if valid { self.pending.take().map(|p| p.expires) } else { None }
    }

    /// Reopens a code taken by a pairing that then failed, unless another code was opened meanwhile.
    pub fn restore(&mut self, code: String, expires: Instant) {
        if self.pending.is_none() {
            self.pending = Some(Pending { code, expires });
        }
    }
}

/// `HYD-XXXX-XXXX` from the OS CSPRNG (40 bits).
fn new_code() -> String {
    // Bytes 0-5 and 10-11 of a v4 UUID are fully random (6 and 8 carry the version and variant).
    let bytes = Uuid::new_v4().into_bytes();
    let chars: Vec<char> = [0, 1, 2, 3, 4, 5, 10, 11].iter().map(|&i| ALPHABET[(bytes[i] & 31) as usize] as char).collect();
    let (a, b) = chars.split_at(4);
    format!("HYD-{}-{}", a.iter().collect::<String>(), b.iter().collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_use_the_unambiguous_alphabet() {
        for _ in 0..200 {
            let code = new_code();
            assert_eq!(code.len(), 13);
            assert!(code.starts_with("HYD-") && code.as_bytes()[8] == b'-', "{code}");
            assert!(code[4..].bytes().filter(|&b| b != b'-').all(|b| ALPHABET.contains(&b)), "{code}");
        }
    }

    #[test]
    fn restore_does_not_replace_a_newer_code() {
        let now = Instant::now();
        let mut p = Pairing::default();
        let old = p.create(now);
        let expires = p.take(&old, now).unwrap();
        assert_eq!(expires, now + CODE_TTL);
        p.restore(old.clone(), expires);
        assert_eq!(p.take(&old, now), Some(expires), "restored with its expiry");
        let new = p.create(now);
        p.restore(old.clone(), expires);
        assert_eq!(p.take(&old, now), None);
        assert!(p.take(&new, now).is_some());
    }
}
