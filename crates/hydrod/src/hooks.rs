//! Agent hooks: what Claude Code, Codex and gentle-shell (Pi) report through `POST /api/hooks/{agent}` (usually
//! via `hydrod hook <agent>`), turned into the console's agent state and activity.
//!
//! Only the main agent counts: events of background subagents are dropped, so they neither change the state nor
//! notify.

pub mod install;

use std::time::{Duration, Instant};

use hydro_proto::AgentState;
use serde_json::Value;

/// Agents that report through hooks.
pub const AGENTS: [&str; 3] = ["claude", "codex", "pi"];
/// Largest accepted hook request.
pub const BODY_LIMIT: usize = 64 * 1024;
/// A hook's state wins over the terminal guess for this long after the agent's last hook.
pub const FRESH: Duration = Duration::from_secs(10 * 60);
/// Longest activity text kept, in characters.
pub const TEXT_MAX: usize = 200;
/// Longest string and array `hydrod hook` forwards, so large tool inputs (a file being written) still fit.
const FORWARD_STRING_MAX: usize = 1024;
const FORWARD_ARRAY_MAX: usize = 64;
/// Header naming the console a hook comes from (`HYDRO_CONSOLE_ID`).
pub const CONSOLE_HEADER: &str = "x-hydro-console";

/// What a hook event means for the console's agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signal {
    /// Nothing for the main agent: a subagent's event, or one that says nothing about its state.
    Ignore,
    /// The agent's session ended: the terminal guess takes over again.
    Clear,
    Set {
        state: AgentState,
        text: Option<String>,
        /// Notify when this changes the state: waiting for the user, or the end of a turn.
        notify: bool,
    },
}

/// The last state an agent reported through its hooks.
#[derive(Debug, Clone)]
pub struct Reported {
    pub kind: &'static str,
    pub state: AgentState,
    pub text: Option<String>,
    /// RFC 3339 UTC.
    pub since: String,
    pub at: Instant,
}

impl Reported {
    /// Still wins over the terminal guess for an agent of `kind` found running since `found`.
    pub fn fresh(&self, kind: &str, found: Instant, now: Instant) -> bool {
        self.kind == kind && self.at >= found && now.saturating_duration_since(self.at) < FRESH
    }
}

/// The signal of `agent`'s event; `None` when `agent` is not one of [`AGENTS`].
pub fn signal(agent: &str, event: &Value) -> Option<Signal> {
    Some(match agent {
        "claude" => claude_or_codex(event),
        "codex" if event.get("hook_event_name").is_none() && event.get("type").is_some() => codex_notify(event),
        "codex" => claude_or_codex(event),
        "pi" => pi(event),
        _ => return None,
    })
}

fn set(state: AgentState, text: Option<String>, notify: bool) -> Signal {
    Signal::Set { state, text, notify }
}

/// Claude Code and Codex command hooks share their event names and fields.
fn claude_or_codex(e: &Value) -> Signal {
    // Claude sets `agent_id` only inside a subagent.
    if e.get("agent_id").is_some_and(|a| !a.is_null()) {
        return Signal::Ignore;
    }
    let event = str_of(e, "hook_event_name").unwrap_or_default();
    match event {
        "SessionStart" => set(AgentState::Idle, None, false),
        "UserPromptSubmit" => set(AgentState::Working, text(str_of(e, "prompt")), false),
        "PreToolUse" | "PostToolUse" => set(AgentState::Working, tool(e, "tool_name", "tool_input"), false),
        "PermissionRequest" => {
            let what = tool(e, "tool_name", "tool_input").map(|t| format!("Permission: {t}"));
            set(AgentState::Waiting, text(what.as_deref()), true)
        }
        "Notification" => match str_of(e, "notification_type") {
            // Claude reminds an idle user after a while; the end of the turn already notified.
            Some("idle_prompt") => set(AgentState::Waiting, text(str_of(e, "message")), false),
            None | Some("permission_prompt" | "elicitation_dialog" | "elicitation_url_dialog") => {
                set(AgentState::Waiting, text(str_of(e, "message")), true)
            }
            Some(_) => Signal::Ignore,
        },
        "Stop" => set(AgentState::Idle, text(str_of(e, "last_assistant_message")), true),
        "SessionEnd" => Signal::Clear,
        _ => Signal::Ignore,
    }
}

/// Codex's `notify` program gets one JSON argument with a `type`.
fn codex_notify(e: &Value) -> Signal {
    match str_of(e, "type") {
        Some("agent-turn-complete") => set(AgentState::Idle, text(str_of(e, "last-assistant-message")), true),
        Some("approval-requested") => set(AgentState::Waiting, text(str_of(e, "message")), true),
        _ => Signal::Ignore,
    }
}

/// Events the gentle-shell extension (`assets/pi-hooks.mjs`) forwards:
/// `{ "event", "toolName"?, "args"?, "message"?, "last_message"?, "prompt"?, "mode"?, "child"? }`.
fn pi(e: &Value) -> Signal {
    let child = e.get("child").and_then(Value::as_bool).unwrap_or(false);
    let mode = str_of(e, "mode");
    if child || mode.is_some_and(|m| m != "tui") {
        return Signal::Ignore;
    }
    let message = || text(str_of(e, "message").or_else(|| str_of(e, "title")));
    match str_of(e, "event").or_else(|| str_of(e, "type")).unwrap_or_default() {
        "agent_start" => set(AgentState::Working, text(str_of(e, "prompt")), false),
        "tool_execution_start" => {
            let name = if e.get("toolName").is_some() { "toolName" } else { "tool_name" };
            set(AgentState::Working, tool(e, name, "args"), false)
        }
        "ui_prompt_start" => set(AgentState::Waiting, message(), true),
        "ui_prompt_end" => set(AgentState::Working, None, false),
        "agent_settled" => {
            let last = str_of(e, "last_message").or_else(|| str_of(e, "message"));
            set(AgentState::Idle, text(last), true)
        }
        _ => Signal::Ignore,
    }
}

fn str_of<'a>(e: &'a Value, key: &str) -> Option<&'a str> {
    e.get(key).and_then(Value::as_str)
}

/// `Tool: input summary`: the command, file, pattern or URL it works on.
fn tool(e: &Value, name_key: &str, input_key: &str) -> Option<String> {
    let name = str_of(e, name_key)?;
    let input = e.get(input_key);
    let summary = ["command", "cmd", "file_path", "path", "pattern", "url", "query", "description", "prompt"]
        .iter()
        .find_map(|k| match input?.get(k)? {
            Value::String(s) => Some(s.clone()),
            // Codex runs commands as argument lists.
            Value::Array(parts) => Some(parts.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")),
            _ => None,
        });
    text(Some(&match summary {
        Some(s) if !s.trim().is_empty() => format!("{name}: {s}"),
        _ => name.to_string(),
    }))
}

/// One line of at most [`TEXT_MAX`] characters; `None` when empty.
pub fn text(s: Option<&str>) -> Option<String> {
    let line = s?.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.is_empty() {
        return None;
    }
    if line.chars().count() <= TEXT_MAX {
        return Some(line);
    }
    Some(line.chars().take(TEXT_MAX - 1).chain(['…']).collect())
}

/// Cuts long strings and arrays so a hook payload fits [`BODY_LIMIT`]; only their beginnings are ever shown.
pub fn shrink(v: &mut Value) {
    match v {
        Value::String(s) if s.chars().count() > FORWARD_STRING_MAX => *s = s.chars().take(FORWARD_STRING_MAX).collect(),
        Value::Array(items) => {
            items.truncate(FORWARD_ARRAY_MAX);
            items.iter_mut().for_each(shrink);
        }
        Value::Object(map) => map.values_mut().for_each(shrink),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn text_is_one_bounded_line() {
        assert_eq!(text(Some("  a\n b\t")), Some("a b".into()));
        assert_eq!(text(Some(" \n")), None);
        let long = text(Some(&"é".repeat(500))).unwrap();
        assert_eq!(long.chars().count(), TEXT_MAX);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn a_pi_prompt_that_closes_means_working_again() {
        let s = signal("pi", &json!({ "event": "ui_prompt_end", "mode": "tui" }));
        assert_eq!(s, Some(set(AgentState::Working, None, false)));
        assert_eq!(signal("pi", &json!({ "event": "ui_prompt_end", "mode": "rpc" })), Some(Signal::Ignore));
    }

    #[test]
    fn a_claude_url_elicitation_waits_for_the_user() {
        let e = json!({ "hook_event_name": "Notification", "notification_type": "elicitation_url_dialog", "message": "Open the login page" });
        assert_eq!(signal("claude", &e), Some(set(AgentState::Waiting, Some("Open the login page".into()), true)));
    }

    #[test]
    fn shrink_cuts_strings_and_arrays() {
        let mut v = json!({ "a": "x".repeat(5000), "b": vec![0; 100], "c": { "d": "y".repeat(2000) } });
        shrink(&mut v);
        assert_eq!(v["a"].as_str().unwrap().len(), FORWARD_STRING_MAX);
        assert_eq!(v["b"].as_array().unwrap().len(), FORWARD_ARRAY_MAX);
        assert_eq!(v["c"]["d"].as_str().unwrap().len(), FORWARD_STRING_MAX);
    }
}
