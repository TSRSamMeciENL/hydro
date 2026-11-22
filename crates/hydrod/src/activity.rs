//! Whether a console's agent is working or waits for the user, from what it prints and what the user types.
//!
//! Silence alone does not mean the agent asks something: agents load for many seconds without printing, and a TUI
//! keeps writing terminal sequences (window titles, cursor moves, modes, queries) while idle. So only output with
//! visible text counts as work, the same screen drawn again at the same place does not, and an agent waits for the
//! user only after it worked on what the user typed and then went quiet. Typing is not a turn: only Enter is, and the
//! echo of the other keys (the prompt line drawn again) is not work.

use std::time::{Duration, Instant};

use hydro_proto::AgentState;

/// An agent that printed nothing visible for this long stopped working.
pub const QUIET: Duration = Duration::from_secs(4);
/// A just-started agent is loading for this long, whatever it prints or not (gentle-shell shows its last startup
/// notice about 21 s after it starts).
pub const STARTUP_GRACE: Duration = Duration::from_secs(30);
/// After the user typed, the agent is taken to be working on it for this long.
pub const INPUT_GRACE: Duration = Duration::from_secs(8);
/// Output this soon after a key other than Enter is its echo, not the agent working.
pub const ECHO: Duration = Duration::from_secs(1);

/// A console's output and input times, for its agent's state.
#[derive(Default, Clone)]
pub struct Activity {
    /// Output parsing state, kept across reads: a sequence may be split between them.
    scan: Scan,
    /// The last output chunk drawn at an explicit position, to recognize it being drawn again.
    last_drawn: Vec<u8>,
    /// The last output with visible text.
    last_visible: Option<Instant>,
    /// The last time the user pressed Enter: a turn for the agent.
    last_input: Option<Instant>,
    /// The last key other than Enter since then (typing, moving around), whose echo is not work.
    last_key: Option<Instant>,
}

impl Activity {
    pub fn output(&mut self, at: Instant, data: &[u8]) {
        let mut visible = false;
        let mut positioned = false;
        self.scan.feed(data, |t| match t {
            Token::Text(b) => visible |= b > b' ' && b != 0x7f,
            Token::Csi { final_byte: b'H' | b'f' | b'G' | b'd', .. } => positioned = true,
            _ => {}
        });
        if positioned {
            let repaint = self.last_drawn == data;
            self.last_drawn = data.to_vec();
            if repaint {
                return;
            }
        }
        let echo = self.last_key.is_some_and(|k| at.saturating_duration_since(k) < ECHO);
        if visible && !echo {
            self.last_visible = Some(at);
        }
    }

    pub fn input(&mut self, at: Instant, data: &[u8]) {
        if !is_user_input(data) {
            return;
        }
        if is_enter(data) {
            self.last_input = Some(at);
            self.last_key = None;
        } else {
            self.last_key = Some(at);
        }
    }

    /// The state at `now` of an agent found running since `since`.
    pub fn state(&self, since: Instant, now: Instant) -> AgentState {
        let printing = self.last_visible.is_some_and(|v| v >= since && now.saturating_duration_since(v) < QUIET);
        match self.last_input.filter(|i| *i >= since) {
            // Nobody asked it anything since it started: loading, then working on its own or idle.
            None if now.saturating_duration_since(since) < STARTUP_GRACE => AgentState::Starting,
            None if printing => AgentState::Working,
            None => AgentState::Idle,
            Some(input) => {
                let answered = self.last_visible.is_some_and(|v| v >= input);
                if printing || now.saturating_duration_since(input) < INPUT_GRACE {
                    AgentState::Working
                } else if answered {
                    AgentState::Waiting
                } else {
                    AgentState::Idle
                }
            }
        }
    }
}

/// Whether a client's input comes from the user: text, Enter and other control keys, Escape, Alt+key, or a key
/// sequence (arrows, Home/End, function keys, kitty keys). Terminals answer queries through the same channel with
/// cursor and color reports, device attributes, focus and mouse reports; those are not the user typing.
fn is_user_input(data: &[u8]) -> bool {
    from_user(data, false)
}

/// Whether a client's input shows the user using that client: what [`is_user_input`] accepts, plus mouse reports
/// (a tap or click in a TUI). Terminal replies are not.
pub fn is_interaction(data: &[u8]) -> bool {
    from_user(data, true)
}

fn from_user(data: &[u8], mouse: bool) -> bool {
    let mut scan = Scan::default();
    let mut user = false;
    scan.feed(data, |t| match t {
        Token::Text(_) | Token::EscKey | Token::Ss3 => user = true,
        Token::Csi { private: false, final_byte } => user |= b"ABCDEFHPQSZ~u".contains(&final_byte),
        // SGR mouse reports, `CSI < b;x;y M` (press) or `m` (release).
        Token::Csi { private: true, final_byte: b'M' | b'm' } => user |= mouse,
        Token::Csi { .. } | Token::Str => {}
    });
    // A lone ESC is the Escape key.
    user || scan.state == State::Esc
}

/// Whether the user's input submits something: Enter, plain or as a kitty key (`CSI 13 u`, with modifiers `CSI 13;…u`).
fn is_enter(data: &[u8]) -> bool {
    data.iter().any(|&b| b == b'\r' || b == b'\n') || find(data, b"\x1b[13u") || find(data, b"\x1b[13;")
}

fn find(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// What a terminal byte stream is made of, sequence by sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    /// A byte outside any escape sequence: text or a C0 control.
    Text(u8),
    /// `ESC [ params final`; `private` when the parameters start with `<`, `=`, `>` or `?`.
    Csi { private: bool, final_byte: u8 },
    /// `ESC O x`: function and application-mode cursor keys.
    Ss3,
    /// ESC with one more byte: Alt+key, or a short escape such as `ESC 7`.
    EscKey,
    /// An OSC, DCS, APC, PM or SOS string, ended by BEL or ST.
    Str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum State {
    #[default]
    Ground,
    Esc,
    Csi { private: Option<bool> },
    Ss3,
    Str,
    StrEsc,
}

#[derive(Debug, Clone, Default)]
struct Scan {
    state: State,
}

impl Scan {
    fn feed(&mut self, data: &[u8], mut emit: impl FnMut(Token)) {
        for &b in data {
            self.state = match (self.state, b) {
                (State::Ground, 0x1b) => State::Esc,
                (State::Ground, _) => {
                    emit(Token::Text(b));
                    State::Ground
                }
                (State::Esc, b'[') => State::Csi { private: None },
                (State::Esc, b'O') => State::Ss3,
                (State::Esc, b']' | b'P' | b'_' | b'^' | b'X') => State::Str,
                (State::Esc, 0x1b) => {
                    emit(Token::EscKey);
                    State::Esc
                }
                (State::Esc, _) => {
                    emit(Token::EscKey);
                    State::Ground
                }
                (State::Csi { private }, 0x40..=0x7e) => {
                    emit(Token::Csi { private: private.unwrap_or(false), final_byte: b });
                    State::Ground
                }
                (State::Csi { private: None }, _) => State::Csi { private: Some(matches!(b, b'<'..=b'?')) },
                (State::Csi { private }, _) => State::Csi { private },
                (State::Ss3, _) => {
                    emit(Token::Ss3);
                    State::Ground
                }
                (State::Str, 0x07) | (State::StrEsc, b'\\') => {
                    emit(Token::Str);
                    State::Ground
                }
                (State::Str | State::StrEsc, 0x1b) => State::StrEsc,
                (State::Str | State::StrEsc, _) => State::Str,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use AgentState::*;

    const SEC: Duration = Duration::from_secs(1);

    /// An agent started at `t0`, and the activity of its console.
    fn started() -> (Instant, Activity) {
        (Instant::now(), Activity::default())
    }

    /// An agent past its startup, with the user's input at `t` and visible output at `t + 1s`.
    fn after_a_turn() -> (Instant, Instant, Activity) {
        let (t0, mut a) = started();
        let t = t0 + STARTUP_GRACE + SEC;
        a.input(t, b"fix the bug\r");
        a.output(t + SEC, b"\x1b[5;1HThinking...");
        (t0, t, a)
    }

    #[test]
    fn a_loading_agent_is_starting_not_waiting() {
        let (t0, mut a) = started();
        assert_eq!(a.state(t0, t0), Starting, "nothing printed yet");
        a.output(t0 + SEC, b"gentle-shell: loading extensions\r\n");
        // gentle-shell prints a warning, then loads for 12 s without printing anything.
        assert_eq!(a.state(t0, t0 + 2 * SEC), Starting);
        assert_eq!(a.state(t0, t0 + 13 * SEC), Starting, "a silent load is not a question");
        a.output(t0 + 14 * SEC, b"\x1b[?2026h\x1b[1;1H> type a message");
        assert_eq!(a.state(t0, t0 + 15 * SEC), Starting);
        // Loaded and quiet, and nobody asked it anything: idle, not waiting for the user.
        assert_eq!(a.state(t0, t0 + STARTUP_GRACE), Idle);
        assert_eq!(a.state(t0, t0 + STARTUP_GRACE * 10), Idle);
    }

    #[test]
    fn output_that_only_repaints_is_not_work() {
        let (t0, mut a) = started();
        let ready = t0 + STARTUP_GRACE;
        // Title updates (ConPTY reports each child's title), cursor moves, modes, kitty graphics, color queries.
        let repaints: [&[u8]; 6] = [
            b"\x1b]0;npm view\x07",
            b"\x1b]0;\xcf\x80 - work\x1b\\",
            b"\x1b[?25l\x1b[12;3H\x1b[?25h",
            b"\x1b[?2026h\x1b[2J\x1b[H\x1b[?2026l",
            b"\x1b_Ga=d,d=A,q=2\x1b\\",
            b"\x1b]10;?\x07\x1b]11;?\x07\x1b[c",
        ];
        for (i, r) in repaints.iter().enumerate() {
            let at = ready + SEC * i as u32;
            a.output(at, r);
            assert_eq!(a.state(t0, at), Idle, "{r:?}");
        }
        // A sequence split across reads does not leak its text.
        let at = ready + 10 * SEC;
        a.output(at, b"\x1b]0;npm vi");
        a.output(at, b"ew\x07");
        assert_eq!(a.state(t0, at), Idle, "split title");
        // The same screen drawn again at the same place is a repaint; a new spinner frame is work.
        let at = ready + 20 * SEC;
        a.output(at, b"\x1b[30;1H\x1b[2m~/work  main\x1b[0m");
        a.output(at + 5 * SEC, b"\x1b[30;1H\x1b[2m~/work  main\x1b[0m");
        assert_eq!(a.state(t0, at + 5 * SEC), Idle, "identical repaint");
        a.output(at + 6 * SEC, b"\x1b[30;1H\xe2\xa0\x8b Working");
        assert_eq!(a.state(t0, at + 6 * SEC), Working, "visible output after startup is work");
    }

    #[test]
    fn waiting_needs_work_since_the_users_input_then_quiet() {
        let (t0, t, a) = after_a_turn();
        assert_eq!(a.state(t0, t + 2 * SEC), Working);
        assert_eq!(a.state(t0, t + SEC + QUIET - SEC), Working, "still within the quiet period");
        assert_eq!(a.state(t0, t + INPUT_GRACE), Waiting, "worked, then went quiet");
        // Work without any input since the agent started ends idle, never waiting.
        let (t0, mut b) = started();
        let at = t0 + STARTUP_GRACE + SEC;
        b.output(at, b"compiling...\r\n");
        assert_eq!(b.state(t0, at), Working);
        assert_eq!(b.state(t0, at + QUIET * 5), Idle);
        // Input with no visible answer is worked on for a while, then idle.
        let (t0, mut c) = started();
        let at = t0 + STARTUP_GRACE + SEC;
        c.input(at, b"\r");
        assert_eq!(c.state(t0, at + SEC), Working);
        assert_eq!(c.state(t0, at + INPUT_GRACE), Idle);
    }

    #[test]
    fn typing_and_its_echo_are_not_work() {
        let ms = Duration::from_millis(1);
        let (t0, t, mut a) = after_a_turn();
        let w = t + 30 * SEC;
        assert_eq!(a.state(t0, w), Waiting);
        // Each key redraws the prompt line with what was typed so far.
        for (i, (key, line)) in [(&b"n"[..], "n"), (b"o", "no"), (b"\x7f", "n"), (b"\x1b[D", "n")].into_iter().enumerate() {
            let at = w + SEC * i as u32;
            a.input(at, key);
            a.output(at + 5 * ms, format!("\x1b[40;3H\x1b[K{line}\x1b[40;{}H", 3 + i).as_bytes());
            assert_eq!(a.state(t0, at + 10 * ms), Waiting, "{key:?}");
            assert_eq!(a.state(t0, at + SEC - ms), Waiting, "{key:?}");
        }
        // Enter submits it: a new turn.
        let enter = w + 10 * SEC;
        a.input(enter, b"\r");
        assert_eq!(a.state(t0, enter + SEC), Working);
        // Typing to an agent nobody asked anything yet is not work either.
        let (t0, mut b) = started();
        let at = t0 + STARTUP_GRACE + SEC;
        b.input(at, b"h");
        b.output(at + 5 * ms, b"\x1b[40;3Hh");
        assert_eq!(b.state(t0, at + 10 * ms), Idle);
        // Output once the echo is over is the agent's own.
        b.output(at + 2 * SEC, b"\x1b[5;1HCompiling");
        assert_eq!(b.state(t0, at + 2 * SEC), Working);
    }

    #[test]
    fn user_input_starts_a_new_turn_and_terminal_replies_do_not() {
        let (t0, t, mut a) = after_a_turn();
        let w = t + 30 * SEC;
        assert_eq!(a.state(t0, w), Waiting);
        // xterm.js answers the agent's queries through the same input channel: not the user.
        for reply in [&b"\x1b[1;1R"[..], b"\x1b[?1;2c", b"\x1b[?0u", b"\x1b]11;rgb:0000/0000/0000\x07", b"\x1b[I", b"\x1b[<0;10;5M"] {
            a.input(w, reply);
            assert_eq!(a.state(t0, w + SEC), Waiting, "{reply:?}");
        }
        // Moving around and typing is not a turn: the agent still waits.
        for key in [&b"\x1b[B"[..], b"\x1bOA", b"\x1b", b"y"] {
            let mut b = a.clone();
            b.input(w, key);
            assert_eq!(b.state(t0, w + SEC), Waiting, "{key:?}");
        }
        // Enter is the user starting a turn, plain or as a kitty key.
        for key in [&b"\r"[..], b"y\r", b"\x1b[13u"] {
            let mut b = a.clone();
            b.input(w, key);
            assert_eq!(b.state(t0, w + SEC), Working, "{key:?}");
            assert_eq!(b.state(t0, w + INPUT_GRACE), Idle, "{key:?}: no answer to it");
            b.output(w + 2 * SEC, b"\x1b[6;1HEditing src/main.rs");
            assert_eq!(b.state(t0, w + 2 * SEC + QUIET), Working, "{key:?}: input grace");
            assert_eq!(b.state(t0, w + INPUT_GRACE + QUIET), Waiting, "{key:?}");
        }
        // A tap or click in a TUI is the user using that client, though not a turn; replies are neither.
        assert!(is_interaction(b"\x1b[<0;10;5M") && is_interaction(b"\x1b[<0;10;5m"));
        for key in [&b"\x1b[B"[..], b"\x1bOA", b"\x1b", b"y", b"\r"] {
            assert!(is_interaction(key), "{key:?}");
        }
        for reply in [&b"\x1b[1;1R"[..], b"\x1b[?1;2c", b"\x1b[?0u", b"\x1b]11;rgb:0000/0000/0000\x07", b"\x1b[I", b"\x1b[O"] {
            assert!(!is_interaction(reply), "{reply:?}");
        }
        // Input from before the agent started (typing its name in the shell) is not a turn.
        let (t0, mut c) = started();
        c.input(t0 - SEC, b"gentle-shell\r");
        c.output(t0, b"gentle-shell\r\n");
        assert_eq!(c.state(t0, t0 + STARTUP_GRACE + QUIET), Idle);
    }
}
