//! Claude Code's `PermissionRequest` answered from a paired phone when nobody is at the PC.
//!
//! Claude runs the installed `PermissionRequest` hook before it shows its permission dialog, and takes the hook's
//! `hookSpecificOutput.decision` instead of asking. Hydro's hook therefore blocks only when nobody is at the PC: a
//! client in use on the console keeps today's answer at once (the dialog shows there). Otherwise the daemon keeps the
//! request open here, the console's push carries its id, and a paired device or the owner answers it with
//! `POST /api/approvals/{id}`; the hook prints the decision, which Claude applies. When the request expires, or a
//! client takes the console while it waits, the hook prints nothing and Claude asks as it would without Hydro. The id
//! is closed when the hook that waits on it goes away, so a disconnected client never leaves one behind.
//!
//! The id is random and single-use, it is only ever sent to the devices' phones, and nothing about the request (the
//! tool, its input) travels with it or into the audit log. Every other hook event keeps answering at once.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::watch;
use uuid::Uuid;

/// How long a `PermissionRequest` waits for the phone's answer: long enough for the push to arrive and the user to
/// decide while away, short enough that a request nobody answers does not hold the console for long. Below the
/// `timeout` Hydro installs on the hook ([`HOOK_TIMEOUT_SECS`]).
pub const WAIT: Duration = Duration::from_secs(90);
/// The `timeout`, in seconds, Hydro writes on Claude's `PermissionRequest` hook: [`WAIT`] plus room for the daemon to
/// answer and `hydrod hook` to print it before Claude cancels the hook.
pub const HOOK_TIMEOUT_SECS: u64 = 100;
/// How long `hydrod hook` waits for the daemon's answer: [`WAIT`] plus a moment, so it gives up before Claude does.
pub const REPLY: Duration = Duration::from_secs(WAIT.as_secs() + 4);
/// How often a waiting request looks for a client that took the console: the user is at the PC again and the dialog
/// must show there.
pub const POLL: Duration = Duration::from_millis(200);

/// What the phone answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Behavior {
    Allow,
    Deny,
}

impl Behavior {
    /// The answer `s` names (`"allow"` or `"deny"`), as the endpoint's body spells it.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "allow" => Some(Self::Allow),
            "deny" => Some(Self::Deny),
            _ => None,
        }
    }

    /// The audit event kind of this answer: the result, and nothing else.
    pub fn audit(self) -> &'static str {
        match self {
            Self::Allow => "approval.allow",
            Self::Deny => "approval.deny",
        }
    }

    /// Claude's stdout decision for this answer.
    pub fn decision(self) -> Value {
        let behavior = match self {
            Self::Allow => "allow",
            Self::Deny => "deny",
        };
        json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": { "behavior": behavior } } })
    }
}

/// A request waiting for the phone's answer.
pub struct Waiting {
    /// The id the push carries; random and never reused.
    pub id: String,
    answer: watch::Receiver<Option<Behavior>>,
    /// The requests it is open in: dropping it closes its id, so a handler that stops waiting (its hook's client
    /// disconnected, or Claude gave up on it) never leaves a dead id open on the console.
    approvals: Arc<Approvals>,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.approvals.close(&self.id);
    }
}

impl Waiting {
    /// Waits for the answer: `Some` once [`Approvals::decide`] took this request, `None` when it was closed.
    pub async fn answer(&mut self) -> Option<Behavior> {
        loop {
            if let Some(behavior) = *self.answer.borrow() {
                return Some(behavior);
            }
            self.answer.changed().await.ok()?;
        }
    }
}

/// The requests open right now, at most one per console: a console's agent asks one permission at a time, and one
/// push offering one id is enough.
#[derive(Default)]
pub struct Approvals {
    open: Mutex<HashMap<String, Open>>,
}

struct Open {
    console_id: Uuid,
    answer: watch::Sender<Option<Behavior>>,
}

impl Approvals {
    /// Opens a request for `console_id`; `None` while that console already has one open, which keeps today's answer.
    pub fn open(self: Arc<Self>, console_id: Uuid) -> Option<Waiting> {
        let (id, receiver) = {
            let mut open = self.open.lock().unwrap();
            if open.values().any(|o| o.console_id == console_id) {
                return None;
            }
            let id = Uuid::new_v4().simple().to_string();
            let (answer, receiver) = watch::channel(None);
            open.insert(id.clone(), Open { console_id, answer });
            (id, receiver)
        };
        Some(Waiting { id, answer: receiver, approvals: self })
    }

    /// The id of the request open for `console_id`, for the push that offers the answer; `None` without one.
    pub fn of(&self, console_id: Uuid) -> Option<String> {
        self.open.lock().unwrap().iter().find(|(_, o)| o.console_id == console_id).map(|(id, _)| id.clone())
    }

    /// Takes the request `id` and hands `behavior` to the hook waiting on it. The id is used up here, so a late,
    /// reused or foreign one finds nothing and changes nothing. Returns whether it was open.
    pub fn decide(&self, id: &str, behavior: Behavior) -> bool {
        let Some(open) = self.open.lock().unwrap().remove(id) else { return false };
        let _ = open.answer.send(Some(behavior));
        true
    }

    /// Forgets the request `id` without an answer: its hook falls back to Claude's own dialog. Returns whether it was
    /// still open here, so a caller that closes on expiry or release never audits over a request the phone already
    /// decided (that answer is the caller's to read instead).
    pub fn close(&self, id: &str) -> bool {
        self.open.lock().unwrap().remove(id).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_answers_its_own_request_once() {
        let approvals = Arc::new(Approvals::default());
        let console = Uuid::new_v4();
        let waiting = approvals.clone().open(console).expect("the console has no request open yet");
        assert_eq!(approvals.of(console).as_deref(), Some(waiting.id.as_str()));
        assert_ne!(waiting.id, Uuid::new_v4().simple().to_string(), "the id is random, not a console or a counter");
        assert!(approvals.clone().open(console).is_none(), "one open request per console");
        assert!(approvals.decide(&waiting.id, Behavior::Allow));
        assert!(!approvals.decide(&waiting.id, Behavior::Deny), "the id is used up");
        assert!(approvals.of(console).is_none());
        assert!(!approvals.decide("0123456789abcdef0123456789abcdef", Behavior::Deny), "a foreign id decides nothing");
    }

    #[tokio::test]
    async fn a_waiting_request_gets_its_answer_or_nothing_when_it_is_closed() {
        let approvals = Arc::new(Approvals::default());
        let mut answered = approvals.clone().open(Uuid::new_v4()).expect("opened");
        let id = answered.id.clone();
        assert!(approvals.decide(&id, Behavior::Deny));
        assert_eq!(answered.answer().await, Some(Behavior::Deny));
        let mut closed = approvals.clone().open(Uuid::new_v4()).expect("opened");
        approvals.close(&closed.id);
        assert_eq!(closed.answer().await, None);
    }

    #[test]
    fn the_decision_is_claudes_own_shape_and_the_audit_carries_only_the_result() {
        assert_eq!(
            Behavior::Allow.decision(),
            json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": { "behavior": "allow" } } })
        );
        assert_eq!(Behavior::Deny.decision()["hookSpecificOutput"]["decision"]["behavior"], "deny");
        assert_eq!((Behavior::Allow.audit(), Behavior::Deny.audit()), ("approval.allow", "approval.deny"));
        assert_eq!(Behavior::parse("allow"), Some(Behavior::Allow));
        assert_eq!(Behavior::parse("deny"), Some(Behavior::Deny));
        for bad in ["", "Allow", "yes", "block"] {
            assert_eq!(Behavior::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn closing_reports_whether_it_removed_the_request() {
        let approvals = Arc::new(Approvals::default());
        let waiting = approvals.clone().open(Uuid::new_v4()).expect("opened");
        let id = waiting.id.clone();
        assert!(approvals.close(&id), "still open: this is the expiry the caller audits");
        assert!(!approvals.close(&id), "already gone");
        let decided = approvals.clone().open(Uuid::new_v4()).expect("opened");
        assert!(approvals.decide(&decided.id, Behavior::Allow));
        assert!(!approvals.close(&decided.id), "the phone took it: no expiry is audited over a decision");
    }

    #[test]
    fn dropping_a_waiting_request_frees_its_console() {
        let approvals = Arc::new(Approvals::default());
        let console = Uuid::new_v4();
        let waiting = approvals.clone().open(console).expect("opened");
        let id = waiting.id.clone();
        assert_eq!(approvals.of(console).as_deref(), Some(id.as_str()));
        // Its handler went away (the hook's client disconnected): the console must wait again.
        drop(waiting);
        assert_eq!(approvals.of(console), None);
        assert!(!approvals.close(&id));
        assert!(approvals.clone().open(console).is_some(), "the console waits again");
    }

    #[test]
    fn the_hook_timeout_leaves_room_above_the_wait() {
        assert!(REPLY < Duration::from_secs(HOOK_TIMEOUT_SECS));
        assert!(WAIT < REPLY);
    }
}
