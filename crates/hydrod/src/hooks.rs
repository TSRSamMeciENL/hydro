//! Agent hooks: what Claude Code, Codex and gentle-shell (Pi) report through `POST /api/hooks/{agent}` (usually
//! via `hydrod hook <agent>`), turned into the console's agent state and activity.
//!
//! Only the main agent counts: events of background subagents are dropped, so they neither change the state nor
//! notify. Hooks name the process that sent them ([`PIDS_HEADER`]); the daemon drops those not sent by the console's
//! main agent (any process of its launcher chain, see [`crate::agents::main_chain`]), such as a subagent or model
//! bridge that inherited the console's environment, and logs one line with the reason for each hook it drops.
//!
//! Only these signals make an agent wait for the user; for agents with hooks the terminal guess never does.

pub mod install;
pub mod wsl;

use std::time::Instant;

use hydro_proto::AgentState;
use serde_json::Value;

/// Agents that report through hooks.
pub const AGENTS: [&str; 3] = ["claude", "codex", "pi"];
/// Largest accepted hook request.
pub const BODY_LIMIT: usize = 64 * 1024;
/// Longest activity text kept, in characters.
pub const TEXT_MAX: usize = 200;
/// What a console's agent says while a subagent of it needs the user: its own words are never forwarded.
pub const SUBAGENT_ASKS: &str = "Un subagente necesita respuesta";
/// Longest string and array `hydrod hook` forwards, so large tool inputs (a file being written) still fit.
const FORWARD_STRING_MAX: usize = 1024;
const FORWARD_ARRAY_MAX: usize = 64;
/// Header naming the console a hook comes from (`HYDRO_CONSOLE_ID`).
pub const CONSOLE_HEADER: &str = "x-hydro-console";
/// Header with the pids of the process a hook comes from, nearest first, comma separated: `hydrod hook` sends its
/// ancestors (the agent that ran it among them), the Pi extension its own pid. Without it the hook is taken to come
/// from the main agent, as from older clients.
pub const PIDS_HEADER: &str = "x-hydro-pids";
/// Header with the Linux ancestors of a hook sent from inside WSL, nearest first, as `pid:name` pairs: the script
/// hydrod installs into the distro (`assets/wsl-hook.sh`) and the Pi extension there send it. A hook carrying it is
/// judged by these pids alone, since a Linux pid means nothing in Windows' process table.
pub const LINUX_HEADER: &str = "x-hydro-linux";
/// Header naming the distro a hook comes from (`WSL_DISTRO_NAME`), so hydrod knows which distro to look in for the
/// agent's processes. Validated before it reaches a `wsl.exe` command line ([`wsl::valid_distro`]).
pub const DISTRO_HEADER: &str = "x-hydro-distro";
/// Largest accepted hook request from inside a distro: the script cannot reduce an event (the distro may have no node,
/// jq or python), so hydrod takes a larger one and reduces it itself ([`shrink`]). Every other sender keeps
/// [`BODY_LIMIT`]; anything above this bound is refused for everybody.
pub const LINUX_BODY_LIMIT: usize = 1024 * 1024;
/// Most pids read from [`PIDS_HEADER`] or sent by `hydrod hook`.
pub const PIDS_MAX: usize = 16;

/// One of a hook's Linux ancestors: a pid inside the distro and its process name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinuxPid {
    pub pid: u32,
    pub name: String,
}

/// What a hook event means for the console's agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signal {
    /// Nothing for the main agent: a subagent's event, or one that says nothing about its state.
    Ignore,
    /// The agent's session ended: the terminal guess takes over again.
    Clear,
    /// The agent reminds an idle user that it waits for a prompt: idle, unless it already waits on a question.
    Remind,
    /// A Pi prompt ended: it goes back to work only when it was waiting on that prompt (see [`Signal::Set`]), so a
    /// passive overlay closing never leaves it looking busy.
    PromptEnd,
    /// A subagent of the main agent asks the user, through its parent: the agent waits on it, and it goes back to the
    /// report it had when the last one is answered.
    SubagentWait,
    /// The last subagent that asked the user is done: back to the state and text reported before it asked.
    SubagentDone,
    /// New activity text for the state already reported, which never changes: a failed compaction, a provider limit,
    /// the progress of a todo list.
    Activity {
        text: Option<String>,
    },
    /// A Claude Code turn's `Stop`: it may still go on, since another command hook on `Stop` can block it and Claude
    /// then continues the turn. The daemon decides whether that turn's "finished" is held back.
    Stop {
        text: Option<String>,
    },
    /// The `Stop` of a Claude turn that continued after another hook blocked it (`stop_hook_active`): this is the
    /// continuation's own end, so a held "finished" is released now. Codex has no such field or second chance.
    StopContinuation {
        text: Option<String>,
    },
    /// How many background jobs the console's Pi runs (its `bash_background` / `monitor`): only that count is ever
    /// reported, never a job's command, label, path or output. A count above zero keeps it working and holds a finished
    /// turn back, the way its subagents do.
    Jobs {
        running: u32,
    },
    Set {
        state: AgentState,
        text: Option<String>,
        /// Notify when this changes the state; the kind of notice decides its title, its text and its priority.
        notice: Option<Notice>,
    },
}

/// Why an agent is worth a notification, which also says how it reads and how urgently it is pushed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// It waits for the user: a question, a permission or a review authorization.
    Waiting,
    /// It finished its turn.
    Finished,
    /// Its turn stopped with an error.
    Failed,
    /// Its turn was cancelled (Escape): idle, and not worth waking a phone for.
    Cancelled,
}

/// The last state an agent reported through its hooks.
#[derive(Debug, Clone)]
pub struct Reported {
    pub kind: &'static str,
    /// The agent process that reported it.
    pub pid: u32,
    pub state: AgentState,
    pub text: Option<String>,
    /// RFC 3339 UTC.
    pub since: String,
    /// It settled while its subagents still ran: "finished" is notified once they have all ended.
    pub finish: Option<Finish>,
}

/// A "finished" notification held back until the main agent's subagents have ended, or until a Claude `Stop` that may
/// be continued by another hook really settles.
#[derive(Debug, Clone)]
pub struct Finish {
    /// When the monitor first saw no subagent left, while the agent stayed settled.
    pub clear_since: Option<Instant>,
    /// Until when a Claude turn's `Stop` is held because another command hook on `Stop` may continue it; `None` for a
    /// turn only waiting on its subagents or jobs.
    pub stop_hold: Option<Instant>,
}

impl Reported {
    /// Wins over the terminal guess while the same agent process (`kind`, `pid`) runs.
    pub fn of(&self, kind: &str, pid: u32) -> bool {
        self.kind == kind && self.pid == pid
    }
}

/// The signal of `agent`'s event; `None` when `agent` is not one of [`AGENTS`].
pub fn signal(agent: &str, event: &Value) -> Option<Signal> {
    Some(match agent {
        "claude" => claude_or_codex(event, true),
        "codex" if event.get("hook_event_name").is_none() && event.get("type").is_some() => codex_notify(event),
        "codex" => claude_or_codex(event, false),
        "pi" => pi(event),
        _ => return None,
    })
}

fn set(state: AgentState, text: Option<String>, notice: Option<Notice>) -> Signal {
    Signal::Set { state, text, notice }
}

/// Whether `agent`'s event is Claude's `PermissionRequest`, the only hook Hydro may hold for the phone's answer: a
/// `Notification` (a permission prompt, an elicitation, an older untyped one) only says the agent waits, and nothing
/// about it can be decided from a phone.
pub fn permission_request(agent: &str, event: &Value) -> bool {
    agent == "claude" && str_of(event, "hook_event_name") == Some("PermissionRequest")
}

/// Claude Code and Codex command hooks share their event names and fields; `claude` tells the two `Stop`s apart.
fn claude_or_codex(e: &Value, claude: bool) -> Signal {
    // Claude sets `agent_id` only inside a subagent.
    if e.get("agent_id").is_some_and(|a| !a.is_null()) {
        return Signal::Ignore;
    }
    let event = str_of(e, "hook_event_name").unwrap_or_default();
    match event {
        // Idle, but never over a question the user still has to answer (startup dialogs race the session start).
        "SessionStart" => Signal::Remind,
        "UserPromptSubmit" => set(AgentState::Working, text(str_of(e, "prompt")), None),
        "PreToolUse" | "PostToolUse" => set(AgentState::Working, tool(e, "tool_name", "tool_input"), None),
        "PermissionRequest" => {
            let what = tool(e, "tool_name", "tool_input").map(|t| format!("Permiso: {t}"));
            set(AgentState::Waiting, text(what.as_deref()), Some(Notice::Waiting))
        }
        "Notification" => match str_of(e, "notification_type") {
            // Claude reminds an idle user after a while (older versions without a type): nobody asked anything.
            Some("idle_prompt") => Signal::Remind,
            None if str_of(e, "message").is_some_and(|m| m.contains("waiting for your input")) => Signal::Remind,
            None | Some("permission_prompt" | "elicitation_dialog" | "elicitation_url_dialog") => {
                set(AgentState::Waiting, text(str_of(e, "message")), Some(Notice::Waiting))
            }
            Some(_) => Signal::Ignore,
        },
        // A Claude turn that stops may go on: `stop_hook_active` is set on the continuation's own `Stop`, after
        // another `Stop` hook blocked the earlier one. Codex has no such field nor a way to continue.
        "Stop" if claude => {
            let text = text(str_of(e, "last_assistant_message"));
            match e.get("stop_hook_active").and_then(Value::as_bool) {
                Some(true) => Signal::StopContinuation { text },
                _ => Signal::Stop { text },
            }
        }
        "Stop" => set(AgentState::Idle, text(str_of(e, "last_assistant_message")), Some(Notice::Finished)),
        "SessionEnd" => Signal::Clear,
        _ => Signal::Ignore,
    }
}

/// Codex's `notify` program gets one JSON argument with a `type`.
fn codex_notify(e: &Value) -> Signal {
    match str_of(e, "type") {
        Some("agent-turn-complete") => set(AgentState::Idle, text(str_of(e, "last-assistant-message")), Some(Notice::Finished)),
        Some("approval-requested") => set(AgentState::Waiting, text(str_of(e, "message")), Some(Notice::Waiting)),
        _ => Signal::Ignore,
    }
}

/// Events the gentle-shell extension (`assets/pi-hooks.mjs`) forwards:
/// `{ "event", "toolName"?, "args"?, "message"?, "kind"?, "tools"?, "last_message"?, "prompt"?, "running"?,
/// "outcome"?, "reason"?, "mode"?, "child"? }`; `session_start` when its session starts (on load, `/new`, `/resume`);
/// `kind` is Pi's prompt kind (`select`, `confirm`, `input`, `editor`, `custom`), absent from an older extension; `tools`
/// names the tools running when a prompt opens; `running` is how many background jobs the session's own registry holds;
/// `outcome` is how a run ended (`completed`, `error`, `aborted`), absent from an older extension; `reason` is why a
/// session shuts down.
fn pi(e: &Value) -> Signal {
    let child = e.get("child").and_then(Value::as_bool).unwrap_or(false);
    let mode = str_of(e, "mode");
    if child || mode.is_some_and(|m| m != "tui") {
        return Signal::Ignore;
    }
    let message = || text(str_of(e, "message").or_else(|| str_of(e, "title")));
    match str_of(e, "event").or_else(|| str_of(e, "type")).unwrap_or_default() {
        // Idle, but never over a question the user still has to answer (startup dialogs race the session start).
        "session_start" => Signal::Remind,
        // Only quitting ends the agent; a reload, a new session, a resume or a fork go on reporting.
        "session_shutdown" if str_of(e, "reason") == Some("quit") => Signal::Clear,
        "agent_start" => set(AgentState::Working, text(str_of(e, "prompt")), None),
        "tool_execution_start" => {
            let name = if e.get("toolName").is_some() { "toolName" } else { "tool_name" };
            set(AgentState::Working, tool(e, name, "args"), None)
        }
        // Pi names no title for `ctx.ui.custom` (`kind: "custom"`), which is both gentle-shell's Panel, a passive
        // overlay that asks the user nothing, and how a tool such as `ask_user_question` asks: it is a question
        // only while such a tool runs. `select`, `confirm`, `input`, `editor` always ask. An older extension names
        // no `kind`: as before.
        "ui_prompt_start" if str_of(e, "kind") == Some("custom") && message().is_none() && !tool_asks(e) => Signal::Ignore,
        "ui_prompt_start" => set(AgentState::Waiting, message(), Some(Notice::Waiting)),
        // gentle-shell's `herdr:blocked`, the main waiting signal of a Pi with gentle-ai: every question, guarded
        // confirmation and review authorization, with the label it blocks on. Its end is a closed prompt.
        "blocked_start" => set(AgentState::Waiting, message(), Some(Notice::Waiting)),
        "blocked_end" => Signal::PromptEnd,
        "ui_prompt_end" => Signal::PromptEnd,
        // A subagent asking its parent needs the user too; only that it asks is ever forwarded.
        "subagent_wait" => Signal::SubagentWait,
        "subagent_done" => Signal::SubagentDone,
        // Only the count: a job's command, label, path or output is never reported, so none can be stored.
        "jobs" => match e.get("running").and_then(Value::as_u64) {
            Some(running) if running <= u32::MAX as u64 => Signal::Jobs { running: running as u32 },
            _ => Signal::Ignore,
        },
        // Compacting is work, and the text says what it is doing.
        "compacting" => set(AgentState::Working, Some("Compactando contexto".into()), None),
        // A failed compaction, a provider limit, the progress of a todo list: text for the state it is already in.
        "activity" => Signal::Activity { text: message() },
        "agent_settled" => {
            let last = str_of(e, "last_message").or_else(|| str_of(e, "message"));
            // A cancelled turn is idle, and an errored one a state of its own; an older extension names no outcome.
            match str_of(e, "outcome") {
                Some("error") => set(AgentState::Error, text(last), Some(Notice::Failed)),
                Some("aborted") => set(AgentState::Idle, text(last), Some(Notice::Cancelled)),
                _ => set(AgentState::Idle, text(last), Some(Notice::Finished)),
            }
        }
        _ => Signal::Ignore,
    }
}

/// Whether one of the tools running when a Pi prompt opened (`tools`) asks the user something: gentle-pi's
/// `ask_user_question` and `ask_user_choice`, and `gentle_review` for its consent dialog. By name and no looser, so
/// the Panel opened beside a long tool (`gentle_review_run`, which drives a whole review) still asks nothing.
fn tool_asks(e: &Value) -> bool {
    let asks = |name: &str| name.starts_with("ask_user") || name == "gentle_review";
    e.get("tools").and_then(Value::as_array).is_some_and(|tools| tools.iter().filter_map(Value::as_str).any(asks))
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

/// What `hydrod hook` sends in [`PIDS_HEADER`]: its ancestors, nearest first (the agent that ran it among them).
/// Blocking.
pub fn sender_pids() -> Vec<u32> {
    crate::procs::ancestors(PIDS_MAX)
}

/// The pids in a [`PIDS_HEADER`] value, nearest first; `None` when it names none.
pub fn pids(header: &str) -> Option<Vec<u32>> {
    let pids: Vec<u32> = header.split(',').filter_map(|p| p.trim().parse().ok()).filter(|&p| p != 0).take(PIDS_MAX).collect();
    (!pids.is_empty()).then_some(pids)
}

/// The ancestors in a [`LINUX_HEADER`] value (`<pid>:<name>`, comma separated), nearest first; `None` when it names
/// none. A name is kept only if it is plain (letters, digits and `. _ + -`), so nothing else reaches a log line.
pub fn linux_pids(header: &str) -> Option<Vec<LinuxPid>> {
    let pids: Vec<LinuxPid> = header
        .split(',')
        .filter_map(|pair| {
            let (pid, name) = pair.trim().split_once(':')?;
            let pid: u32 = pid.trim().parse().ok().filter(|&p| p != 0)?;
            let name: String = name.trim().chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-')).take(32).collect();            Some(LinuxPid { pid, name })
        })
        .take(PIDS_MAX)
        .collect();
    (!pids.is_empty()).then_some(pids)
}

/// The pids of a hook's Linux ancestors as the `Row`s `agents` reads, parents first: each one's parent is the next,
/// since the header is nearest first and nothing else about a Linux process is known here.
pub fn linux_rows(pids: &[LinuxPid]) -> Vec<crate::procs::Row> {
    let mut rows: Vec<crate::procs::Row> = pids
        .iter()
        .enumerate()
        .map(|(i, p)| crate::procs::Row {
            pid: p.pid,
            parent: pids.get(i + 1).map(|next| next.pid),
            name: p.name.clone(),
            exe: None,
            cmd: vec![p.name.clone()],
            cpu: 0.0,
            memory: 0,
            start_time: 0,
            subagent: false,
        })
        .collect();
    rows.reverse();
    rows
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
    fn a_pi_prompt_that_closes_means_working_again_only_when_it_asked_something() {
        // The daemon turns this back into work only for a prompt that was waiting; opening a passive overlay and
        // closing it must leave the agent as it was.
        let s = signal("pi", &json!({ "event": "ui_prompt_end", "mode": "tui" }));
        assert_eq!(s, Some(Signal::PromptEnd));
        assert_eq!(signal("pi", &json!({ "event": "ui_prompt_end", "mode": "rpc" })), Some(Signal::Ignore));
    }

    #[test]
    fn only_a_question_makes_pi_wait() {
        let asks = |e| signal("pi", &e) == Some(set(AgentState::Waiting, Some("Pick one".into()), Some(Notice::Waiting)));
        let titled = json!({ "event": "ui_prompt_start", "mode": "tui", "kind": "select", "title": "Pick one" });
        assert!(asks(titled));
        // A custom prompt with a title asks something; gentle-shell's Panel is a custom prompt with none.
        assert!(asks(json!({ "event": "ui_prompt_start", "mode": "tui", "kind": "custom", "title": "Pick one" })));
        assert_eq!(signal("pi", &json!({ "event": "ui_prompt_start", "mode": "tui", "kind": "custom" })), Some(Signal::Ignore));
        assert_eq!(
            signal("pi", &json!({ "event": "ui_prompt_start", "mode": "tui", "kind": "custom", "title": "  " })),
            Some(Signal::Ignore),
            "a title with nothing in it asks nothing"
        );
        // Pi never titles a custom prompt: it asks only while a tool that asks the user runs.
        let custom = |tools: Value| json!({ "event": "ui_prompt_start", "mode": "tui", "kind": "custom", "tools": tools });
        let waits = Some(set(AgentState::Waiting, None, Some(Notice::Waiting)));
        assert_eq!(signal("pi", &custom(json!(["bash", "ask_user_question"]))), waits);
        assert_eq!(signal("pi", &custom(json!(["gentle_review"]))), waits);
        assert_eq!(signal("pi", &custom(json!(["subagent_run", "task_list", "bash"]))), Some(Signal::Ignore));
        assert_eq!(signal("pi", &custom(json!("ask"))), Some(Signal::Ignore), "not a list of tools");
        // The Panel opened while a review runs asks nothing; only the tools that put a dialog to the user do.
        for busy in ["gentle_review_run", "gentle_review_capture", "gentle_review_scope", "codemode", "gentle_guide"] {
            assert_eq!(signal("pi", &custom(json!([busy]))), Some(Signal::Ignore), "{busy}: the Panel asks nothing");
        }
        assert_eq!(signal("pi", &custom(json!(["codemode", "ask_user_choice"]))), waits);
        // An older extension names no kind: as before.
        assert_eq!(
            signal("pi", &json!({ "event": "ui_prompt_start", "mode": "tui", "message": "Pick one" })),
            Some(set(AgentState::Waiting, Some("Pick one".into()), Some(Notice::Waiting)))
        );
    }

    #[test]
    fn a_pi_jobs_event_is_only_how_many_jobs_run() {
        let jobs = |e: Value| signal("pi", &e);
        let two = Some(Signal::Jobs { running: 2 });
        assert_eq!(jobs(json!({ "event": "jobs", "mode": "tui", "running": 2 })), two);
        assert_eq!(jobs(json!({ "event": "jobs", "mode": "tui", "running": 0 })), Some(Signal::Jobs { running: 0 }));
        // A child session, another mode, and a count that is not a whole non-negative number say nothing.
        for e in [
            json!({ "event": "jobs", "mode": "tui", "running": 1, "child": true }),
            json!({ "event": "jobs", "mode": "rpc", "running": 1 }),
            json!({ "event": "jobs", "mode": "tui", "running": -1 }),
            json!({ "event": "jobs", "mode": "tui", "running": 1.5 }),
            json!({ "event": "jobs", "mode": "tui", "running": "1" }),
            json!({ "event": "jobs", "mode": "tui", "running": null }),
            json!({ "event": "jobs", "mode": "tui" }),
        ] {
            assert_eq!(jobs(e.clone()), Some(Signal::Ignore), "{e}");
        }
    }

    #[test]
    fn a_starting_session_is_idle_and_does_not_notify() {
        let idle = Some(Signal::Remind);
        assert_eq!(signal("pi", &json!({ "event": "session_start", "mode": "tui" })), idle);
        assert_eq!(signal("pi", &json!({ "event": "session_start", "mode": "rpc" })), Some(Signal::Ignore));
        assert_eq!(signal("claude", &json!({ "hook_event_name": "SessionStart", "source": "startup" })), idle);
    }

    #[test]
    fn a_claude_url_elicitation_waits_for_the_user() {
        let e = json!({ "hook_event_name": "Notification", "notification_type": "elicitation_url_dialog", "message": "Open the login page" });
        assert_eq!(signal("claude", &e), Some(set(AgentState::Waiting, Some("Open the login page".into()), Some(Notice::Waiting))));
    }

    #[test]
    fn claudes_idle_reminders_are_not_questions() {
        let typed = json!({ "hook_event_name": "Notification", "notification_type": "idle_prompt", "message": "Claude is waiting for your input" });
        let untyped = json!({ "hook_event_name": "Notification", "message": "Claude is waiting for your input" });
        assert_eq!((signal("claude", &typed), signal("claude", &untyped)), (Some(Signal::Remind), Some(Signal::Remind)));
        let asks = json!({ "hook_event_name": "Notification", "message": "Claude needs your permission to use Bash" });
        assert_eq!(signal("claude", &asks), Some(set(AgentState::Waiting, Some("Claude needs your permission to use Bash".into()), Some(Notice::Waiting))));
    }

    #[test]
    fn a_claude_stop_that_may_continue_is_told_apart_from_its_continuation() {
        let stop = json!({ "hook_event_name": "Stop", "last_assistant_message": "Done." });
        let continued = json!({ "hook_event_name": "Stop", "last_assistant_message": "Done.", "stop_hook_active": true });
        let first = Some(Signal::Stop { text: Some("Done.".into()) });
        assert_eq!(signal("claude", &stop), first);
        assert_eq!(signal("claude", &json!({ "hook_event_name": "Stop", "last_assistant_message": "Done.", "stop_hook_active": false })), first);
        assert_eq!(signal("claude", &continued), Some(Signal::StopContinuation { text: Some("Done.".into()) }));
        // Codex has no continuation and no hook that could block its `Stop`: it finishes at once, as before.
        assert_eq!(
            signal("codex", &stop),
            Some(set(AgentState::Idle, Some("Done.".into()), Some(Notice::Finished)))
        );
    }

    #[test]
    fn pids_are_read_nearest_first_and_bounded() {
        assert_eq!(pids("12, 7,x,0,9"), Some(vec![12, 7, 9]));
        assert_eq!(pids(""), None);
        assert_eq!(pids("a,b"), None);
        let many = (1..100).map(|p| p.to_string()).collect::<Vec<_>>().join(",");
        assert_eq!(pids(&many).unwrap().len(), PIDS_MAX);
    }

    #[test]
    fn linux_ancestors_are_read_nearest_first_and_bounded() {
        let parsed = linux_pids("12:claude, 7:sh, x:y, 0:init, 9:node --mode rpc").unwrap();
        let want: Vec<(u32, &str)> = vec![(12, "claude"), (7, "sh"), (9, "node--moderpc")];
        assert_eq!(parsed.iter().map(|p| (p.pid, p.name.as_str())).collect::<Vec<_>>(), want);
        assert_eq!(linux_pids(""), None);
        assert_eq!(linux_pids("a,b"), None);
        let many = (1..100).map(|p| format!("{p}:sh")).collect::<Vec<_>>().join(",");
        assert_eq!(linux_pids(&many).unwrap().len(), PIDS_MAX);
        // Parents first, as a process tree is ordered: the header lists the nearest ancestor first.
        let rows = linux_rows(&parsed);        assert_eq!(rows.iter().map(|r| r.pid).collect::<Vec<_>>(), vec![9, 7, 12]);
        assert_eq!(rows[0].parent, None);
        assert_eq!(rows[2].parent, Some(7));
    }

    #[test]
    fn shrink_cuts_strings_and_arrays() {
        let mut v = json!({ "a": "x".repeat(5000), "b": vec![0; 100], "c": { "d": "y".repeat(2000) } });
        shrink(&mut v);
        assert_eq!(v["a"].as_str().unwrap().len(), FORWARD_STRING_MAX);
        assert_eq!(v["b"].as_array().unwrap().len(), FORWARD_ARRAY_MAX);
        assert_eq!(v["c"]["d"].as_str().unwrap().len(), FORWARD_STRING_MAX);
    }

    #[test]
    fn a_pi_run_says_how_it_ended() {
        let settled = |e: Value| signal("pi", &e);
        // The two outcomes of a run that is not a plain finish are named by the gentle-pi extension.
        assert_eq!(
            settled(json!({ "event": "agent_settled", "mode": "tui", "outcome": "error", "last_message": "the provider refused" })),
            Some(set(AgentState::Error, Some("the provider refused".into()), Some(Notice::Failed)))
        );
        assert_eq!(
            settled(json!({ "event": "agent_settled", "mode": "tui", "outcome": "aborted", "last_message": "stopped" })),
            Some(set(AgentState::Idle, Some("stopped".into()), Some(Notice::Cancelled)))
        );
        // A finished run, an older extension that names no outcome, and one hydrod does not know: as before.
        let finished = Some(set(AgentState::Idle, Some("done".into()), Some(Notice::Finished)));
        assert_eq!(settled(json!({ "event": "agent_settled", "mode": "tui", "outcome": "completed", "last_message": "done" })), finished);
        assert_eq!(settled(json!({ "event": "agent_settled", "mode": "tui", "last_message": "done" })), finished);
        assert_eq!(settled(json!({ "event": "agent_settled", "mode": "tui", "outcome": "surprising", "last_message": "done" })), finished);
        // An outcome from anything but the main TUI session is no outcome.
        for e in [
            json!({ "event": "agent_settled", "mode": "rpc", "outcome": "error" }),
            json!({ "event": "agent_settled", "mode": "tui", "outcome": "error", "child": true }),
        ] {
            assert_eq!(settled(e.clone()), Some(Signal::Ignore), "{e}");
        }
    }

    #[test]
    fn a_pi_shutdown_clears_the_agent_only_when_the_session_quits() {
        let shutdown = |e: Value| signal("pi", &e);
        assert_eq!(shutdown(json!({ "event": "session_shutdown", "mode": "tui", "reason": "quit" })), Some(Signal::Clear));
        // A reload, a new session, a resume or a fork go on reporting: only quitting ends this agent.
        for e in [
            json!({ "event": "session_shutdown", "mode": "tui", "reason": "reload" }),
            json!({ "event": "session_shutdown", "mode": "tui", "reason": "new" }),
            json!({ "event": "session_shutdown", "mode": "tui", "reason": "resume" }),
            json!({ "event": "session_shutdown", "mode": "tui", "reason": "fork" }),
            json!({ "event": "session_shutdown", "mode": "tui" }),
            json!({ "event": "session_shutdown", "mode": "rpc", "reason": "quit" }),
        ] {
            assert_eq!(shutdown(e.clone()), Some(Signal::Ignore), "{e}");
        }
    }

    #[test]
    fn a_blocked_pi_waits_and_ends_like_a_closed_prompt() {
        let blocked = |e: Value| signal("pi", &e);
        let waits = Some(set(AgentState::Waiting, Some("Esperando tu elección".into()), Some(Notice::Waiting)));
        assert_eq!(blocked(json!({ "event": "blocked_start", "mode": "tui", "message": "Esperando tu elección" })), waits);
        // The label is the only text there is; without one it is still a question.
        assert_eq!(blocked(json!({ "event": "blocked_start", "mode": "tui" })), Some(set(AgentState::Waiting, None, Some(Notice::Waiting))));
        assert_eq!(blocked(json!({ "event": "blocked_end", "mode": "tui" })), Some(Signal::PromptEnd));
        for mode in [json!({ "event": "blocked_start", "mode": "rpc" }), json!({ "event": "blocked_end", "mode": "rpc" })] {
            assert_eq!(blocked(mode.clone()), Some(Signal::Ignore), "{mode}");
        }
    }

    #[test]
    fn a_subagent_asking_its_parent_waits_and_its_answer_gives_the_state_back() {
        assert_eq!(signal("pi", &json!({ "event": "subagent_wait", "mode": "tui" })), Some(Signal::SubagentWait));
        assert_eq!(signal("pi", &json!({ "event": "subagent_done", "mode": "tui" })), Some(Signal::SubagentDone));
        for e in [
            json!({ "event": "subagent_wait", "mode": "rpc" }),
            json!({ "event": "subagent_done", "mode": "rpc" }),
            json!({ "event": "subagent_wait", "mode": "tui", "child": true }),
        ] {
            assert_eq!(signal("pi", &e), Some(Signal::Ignore), "{e}");
        }
    }

    #[test]
    fn compaction_limits_and_todo_progress_are_activity_only() {
        let activity = |message: &str| Some(Signal::Activity { text: Some(message.into()) });
        assert_eq!(signal("pi", &json!({ "event": "compacting", "mode": "tui" })), Some(set(AgentState::Working, Some("Compactando contexto".into()), None)));
        assert_eq!(signal("pi", &json!({ "event": "activity", "mode": "tui", "message": "Falló la compactación" })), activity("Falló la compactación"));
        assert_eq!(signal("pi", &json!({ "event": "activity", "mode": "tui", "message": "Límite del proveedor, reintentando" })), activity("Límite del proveedor, reintentando"));
        assert_eq!(signal("pi", &json!({ "event": "activity", "mode": "tui", "message": "Todos 2/3" })), activity("Todos 2/3"));
        // Nothing to say, or nothing to say it about.
        assert_eq!(signal("pi", &json!({ "event": "activity", "mode": "tui", "message": "  " })), Some(Signal::Activity { text: None }));
        assert_eq!(signal("pi", &json!({ "event": "activity", "mode": "rpc", "message": "x" })), Some(Signal::Ignore));
        assert_eq!(signal("pi", &json!({ "event": "compacting", "mode": "rpc" })), Some(Signal::Ignore));
    }
}
