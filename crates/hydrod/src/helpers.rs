//! A console's helpers: the subagents and background jobs its main Pi agent can stop (agent-state-precision S11).
//!
//! The Pi extension (`assets/pi-hooks.mjs`) discovers gentle-pi's own `agents` and `jobs` services in the TUI and posts a
//! reduced list — kind, opaque id, state and a label, never a command, prompt, path or output. That list is held per
//! console only while its main agent (the pid that posted it) still runs, and only for [`TTL`].
//!
//! The same report is how a cancel reaches the extension: it cannot be pushed to (no socket, no event bus of hydrod's),
//! so it holds one authenticated request open and hydrod answers it with at most one queued command, or with none once
//! [`POLL`] has passed. A read of the list wakes that poll, so a client that looks always gets a report no older than
//! the one it just triggered. Every cancel is audited by kind and result only, never with a label.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hydro_proto::{Helper, HelperKind, HelperState};
use serde_json::Value;
use tokio::sync::Notify;
use uuid::Uuid;

/// How long a reported list is kept when nothing reports it again. A poll holds its request open for [`POLL`], so this
/// covers several of them; a main agent that exited drops its list at once, since the list is only read for it.
pub const TTL: Duration = Duration::from_secs(60);
/// How long one poll waits for a command before hydrod answers it with none.
pub const POLL: Duration = Duration::from_secs(10);
/// Most helpers one report may carry. gentle-pi bounds each of its lists to 50 as well.
pub const LIST_MAX: usize = 50;
/// Longest id, label and status word a report may carry, in characters.
pub const ID_MAX: usize = 128;
pub const LABEL_MAX: usize = 120;
pub const STATUS_MAX: usize = 32;

/// What a helper's owner reported it doing, in hydrod's own closed vocabulary; `None` for a word Hydro does not know,
/// which leaves that helper out of the list (it could not be shown or stopped).
pub fn state_of(status: &str) -> Option<HelperState> {
    Some(match status {
        // gentle-pi's task statuses and its job statuses, rolled up: both call the one cancellable state "running".
        "queued" => HelperState::Queued,
        "running" => HelperState::Running,
        "waiting" => HelperState::Waiting,
        "completed" | "exited" => HelperState::Done,
        "failed" | "timed_out" => HelperState::Failed,
        "cancelled" | "stopped" => HelperState::Cancelled,
        _ => return None,
    })
}

/// `value` as a string Hydro may show, at most `max` characters long; `None` for anything else, a blank one included,
/// one with control characters (a terminal escape in a label would be painted by the UI) and one that is too long to be
/// the id its owner will be asked to stop.
fn text_of(value: Option<&Value>, max: usize) -> Option<String> {
    let text = value?.as_str()?.trim();
    if text.is_empty() || text.chars().count() > max || text.chars().any(char::is_control) {
        return None;
    }
    Some(text.to_string())
}

/// The helpers one report of a console's main agent lists, or `None` when the body is not a report Hydro can trust as a
/// whole: a garbled one leaves the previous list alone instead of being half-believed.
pub fn parse_body(body: &Value) -> Option<Vec<Helper>> {
    let list = body.get("helpers")?.as_array()?;
    if list.len() > LIST_MAX {
        return None;
    }
    let mut out = Vec::with_capacity(list.len());
    for entry in list {
        let kind = match entry.get("kind")?.as_str()? {
            "subagent" => HelperKind::Subagent,
            "job" => HelperKind::Job,
            _ => return None,
        };
        let id = text_of(entry.get("id"), ID_MAX)?;
        let state = state_of(&text_of(entry.get("status"), STATUS_MAX)?)?;
        let label = text_of(entry.get("label"), LABEL_MAX)?;
        out.push(Helper { kind, id, state, label });
    }
    Some(out)
}

/// A cancel hydrod queued for the console's extension, delivered by its next poll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub kind: HelperKind,
    pub id: String,
}

/// Why a cancel was not queued: the console lists no such helper (never reported, already gone, or its main agent
/// restarted). Nothing is changed then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unknown;

struct Console {
    /// The main agent pid that reported the list.
    pid: u32,
    /// When it last did.
    at: Instant,
    entries: Vec<Helper>,
    /// Cancels not delivered yet, oldest first.
    pending: VecDeque<Command>,
    /// Wakes the console's open poll: a queued cancel, or a reader asking for a fresh report.
    wake: Arc<Notify>,
}

impl Console {
    fn new(pid: u32, entries: Vec<Helper>) -> Self {
        Self { pid, at: Instant::now(), entries, pending: VecDeque::new(), wake: Arc::new(Notify::new()) }
    }
}

/// Each console's reported helpers and the cancels waiting for its extension. Cheap to share: the daemon owns one.
#[derive(Default)]
pub struct Registry {
    consoles: Mutex<HashMap<Uuid, Console>>,
    /// How long one poll waits for a command; tests set it to zero, so a poll is never held.
    poll: Mutex<Option<Duration>>,
}

impl Registry {
    /// Records the helpers `pid` — the console's main agent — reported, and returns the switch its poll waits on. A new
    /// main agent replaces both the list and any cancel that was meant for the previous one.
    pub fn report(&self, console: Uuid, pid: u32, entries: Vec<Helper>) -> Arc<Notify> {
        let mut consoles = self.consoles.lock().unwrap();
        let state = consoles.entry(console).or_insert_with(|| Console::new(pid, Vec::new()));
        if state.pid != pid {
            state.pid = pid;
            state.pending.clear();
        }
        state.entries = entries;
        state.at = Instant::now();
        Arc::clone(&state.wake)
    }

    /// The helpers the console's main agent `pid` reported, as long as they are fresh; nothing when the console has no
    /// main agent (it exited) or another one reports now.
    pub fn list(&self, console: Uuid, pid: Option<u32>) -> Vec<Helper> {
        let consoles = self.consoles.lock().unwrap();
        let Some(state) = consoles.get(&console) else { return Vec::new() };
        if Some(state.pid) != pid || state.at.elapsed() > TTL {
            return Vec::new();
        }
        state.entries.clone()
    }

    /// Queues a cancel for the console's extension, if it lists that helper right now, and wakes its poll.
    pub fn queue(&self, console: Uuid, pid: Option<u32>, kind: HelperKind, id: &str) -> Result<(), Unknown> {
        let mut consoles = self.consoles.lock().unwrap();
        let Some(state) = consoles.get_mut(&console) else { return Err(Unknown) };
        if Some(state.pid) != pid || state.at.elapsed() > TTL {
            return Err(Unknown);
        }
        if !state.entries.iter().any(|h| h.kind == kind && h.id == id) {
            return Err(Unknown);
        }
        // Asking twice for the same helper is one command: the owner would answer the second `not_found`.
        if !state.pending.iter().any(|c| c.kind == kind && c.id == id) {
            state.pending.push_back(Command { kind, id: id.to_string() });
        }
        state.wake.notify_one();
        Ok(())
    }

    /// The oldest cancel queued for the console, if any.
    pub fn take(&self, console: Uuid) -> Option<Command> {
        self.consoles.lock().unwrap().get_mut(&console)?.pending.pop_front()
    }

    /// Wakes the console's poll, so a client reading the list gets a report it just asked for.
    pub fn nudge(&self, console: Uuid) {
        if let Some(state) = self.consoles.lock().unwrap().get(&console) {
            state.wake.notify_one();
        }
    }

    /// Forgets a console that is gone.
    pub fn forget(&self, console: Uuid) {
        self.consoles.lock().unwrap().remove(&console);
    }

    /// How long one poll is held before it is answered without a command.
    pub fn poll_timeout(&self) -> Duration {
        self.poll.lock().unwrap().unwrap_or(POLL)
    }

    /// Sets that bound (tests use zero, so a poll is never held).
    pub fn set_poll_timeout(&self, wait: Duration) {
        *self.poll.lock().unwrap() = Some(wait);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn helper(kind: HelperKind, id: &str, label: &str) -> Helper {
        Helper { kind, id: id.into(), state: HelperState::Running, label: label.into() }
    }

    #[test]
    fn a_status_word_maps_into_one_state_or_drops_the_helper() {
        assert_eq!(state_of("running"), Some(HelperState::Running));
        assert_eq!(state_of("exited"), Some(HelperState::Done));
        assert_eq!(state_of("stopped"), Some(HelperState::Cancelled));
        assert_eq!(state_of("timed_out"), Some(HelperState::Failed));
        assert_eq!(state_of("whatever-the-owner-says-next"), None);
    }

    #[test]
    fn a_report_is_taken_whole_or_not_at_all() {
        let ok = json!({ "helpers": [
            { "kind": "subagent", "id": "t1", "status": "running", "label": "reviewer" },
            { "kind": "job", "id": "j1", "status": "exited", "label": "Lint" },
        ]});
        assert_eq!(
            parse_body(&ok),
            Some(vec![helper(HelperKind::Subagent, "t1", "reviewer"), Helper { state: HelperState::Done, ..helper(HelperKind::Job, "j1", "Lint") }])
        );
        // A kind Hydro does not know, a status it cannot map, a missing or blank field, a control character in a label
        // and an oversized list are all reports it cannot trust: none of them is taken.
        for bad in [
            json!({ "helpers": [{ "kind": "daemon", "id": "x", "status": "running", "label": "l" }] }),
            json!({ "helpers": [{ "kind": "job", "id": "x", "status": "?", "label": "l" }] }),
            json!({ "helpers": [{ "kind": "job", "id": "", "status": "running", "label": "l" }] }),
            json!({ "helpers": [{ "kind": "job", "id": "x", "status": "running", "label": "a\u{1b}[31m" }] }),
            json!({ "helpers": [{ "kind": "job", "id": "x", "status": "running" }] }),
            json!({}),
            json!({ "helpers": "none" }),
        ] {
            assert_eq!(parse_body(&bad), None, "{bad}");
        }
        let many = json!({ "helpers": (0..=LIST_MAX).map(|i| json!({ "kind": "job", "id": i.to_string(), "status": "running", "label": "l" })).collect::<Vec<_>>() });
        assert_eq!(parse_body(&many), None);
    }

    #[test]
    fn a_cancel_is_queued_only_for_a_helper_the_console_lists_now() {
        let registry = Registry::default();
        let console = Uuid::new_v4();
        registry.report(console, 7, vec![helper(HelperKind::Subagent, "t1", "reviewer")]);
        assert_eq!(registry.queue(console, Some(7), HelperKind::Job, "t1"), Err(Unknown), "another registry owns it");
        assert_eq!(registry.queue(console, Some(8), HelperKind::Subagent, "t1"), Err(Unknown), "another main agent");
        assert_eq!(registry.queue(console, Some(7), HelperKind::Subagent, "t9"), Err(Unknown));
        assert_eq!(registry.take(console), None, "a refused cancel queues nothing");
        assert_eq!(registry.queue(console, Some(7), HelperKind::Subagent, "t1"), Ok(()));
        assert_eq!(registry.queue(console, Some(7), HelperKind::Subagent, "t1"), Ok(()), "asking twice is no error");
        assert_eq!(registry.take(console), Some(Command { kind: HelperKind::Subagent, id: "t1".into() }));
        assert_eq!(registry.take(console), None, "and it is delivered once");
        // A new main agent of the same console keeps nothing of the previous one's list.
        registry.report(console, 9, Vec::new());
        assert_eq!(registry.list(console, Some(7)), Vec::<Helper>::new());
        assert_eq!(registry.list(console, Some(9)), Vec::new());
        registry.forget(console);
        assert_eq!(registry.queue(console, Some(9), HelperKind::Subagent, "t1"), Err(Unknown));
    }
}
