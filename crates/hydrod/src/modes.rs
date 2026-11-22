//! Terminal private modes set by output that no longer is in a console's scrollback.
//!
//! TUIs set their modes (alternate screen, mouse tracking, bracketed paste) once at start; once the scrollback was
//! trimmed past them, a client replaying it got a terminal without them (phase 14 L4). `Modes` follows the bytes
//! trimmed off, in chunks that may split a sequence, and `restore` gives the sequences that set the same modes again.

/// Sequences longer than this are not mode changes; they are skipped, not stored.
const MAX_PARAMS: usize = 32;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
enum Parser {
    #[default]
    Ground,
    Escape,
    /// Inside `CSI`: its parameter and intermediate bytes so far; None once too long to matter.
    Csi(Option<Vec<u8>>),
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Modes {
    parser: Parser,
    /// 47, 1047 or 1049, the last one set.
    alt_screen: Option<u16>,
    /// Application cursor keys (DECCKM, 1).
    cursor_keys: bool,
    /// The cursor hidden (DECTCEM, 25, reset).
    cursor_hidden: bool,
    /// 9, 1000, 1002 or 1003: one at a time, and resetting any turns tracking off (as xterm.js does).
    mouse: Option<u16>,
    /// 1005, 1006, 1015 or 1016: one at a time, and resetting any goes back to the default encoding.
    mouse_encoding: Option<u16>,
    focus: bool,
    bracketed_paste: bool,
}

impl Modes {
    /// Follows `bytes`, the output that came right after what was fed before.
    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.byte(b);
        }
    }

    /// Whether the bytes so far end inside an escape sequence.
    pub fn in_sequence(&self) -> bool {
        self.parser != Parser::Ground
    }

    /// The sequences that set the modes the fed output left set, the alternate screen first so that what is replayed
    /// after them draws on it. Empty when they are all at a fresh terminal's defaults.
    pub fn restore(&self) -> Vec<u8> {
        let modes = [
            self.alt_screen,
            self.cursor_keys.then_some(1),
            self.mouse,
            self.mouse_encoding,
            self.focus.then_some(1004),
            self.bracketed_paste.then_some(2004),
        ];
        let mut out: Vec<u8> = modes.into_iter().flatten().flat_map(|m| format!("\x1b[?{m}h").into_bytes()).collect();
        if self.cursor_hidden {
            out.extend_from_slice(b"\x1b[?25l");
        }
        out
    }

    fn byte(&mut self, b: u8) {
        match &mut self.parser {
            Parser::Ground => {
                if b == 0x1b {
                    self.parser = Parser::Escape;
                }
            }
            Parser::Escape => match b {
                b'[' => self.parser = Parser::Csi(Some(Vec::new())),
                b'c' => *self = Modes::default(),
                0x1b => {}
                _ => self.parser = Parser::Ground,
            },
            Parser::Csi(seq) => match b {
                0x1b => self.parser = Parser::Escape,
                // CAN and SUB cancel the sequence.
                0x18 | 0x1a => self.parser = Parser::Ground,
                0x20..=0x3f => {
                    if let Some(bytes) = seq {
                        if bytes.len() < MAX_PARAMS {
                            bytes.push(b);
                        } else {
                            *seq = None;
                        }
                    }
                }
                0x40..=0x7e => {
                    let seq = seq.take();
                    self.parser = Parser::Ground;
                    if let Some(bytes) = seq {
                        self.csi(&bytes, b);
                    }
                }
                // Other controls run inside a sequence without ending it.
                0x00..=0x1f | 0x7f => {}
                _ => self.parser = Parser::Ground,
            },
        }
    }

    fn csi(&mut self, seq: &[u8], last: u8) {
        match (seq, last) {
            // DECSTR, soft reset.
            (b"!", b'p') => {
                self.cursor_keys = false;
                self.cursor_hidden = false;
            }
            ([b'?', params @ ..], b'h' | b'l') if params.iter().all(|b| b.is_ascii_digit() || *b == b';') => {
                for mode in params.split(|b| *b == b';').filter_map(|p| std::str::from_utf8(p).ok()?.parse().ok()) {
                    self.private_mode(mode, last == b'h');
                }
            }
            _ => {}
        }
    }

    fn private_mode(&mut self, mode: u16, set: bool) {
        let one_of = |current: &mut Option<u16>| *current = set.then_some(mode);
        match mode {
            1 => self.cursor_keys = set,
            25 => self.cursor_hidden = !set,
            47 | 1047 | 1049 => one_of(&mut self.alt_screen),
            9 | 1000 | 1002 | 1003 => one_of(&mut self.mouse),
            1005 | 1006 | 1015 | 1016 => one_of(&mut self.mouse_encoding),
            1004 => self.focus = set,
            2004 => self.bracketed_paste = set,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn restore_after(chunks: &[&[u8]]) -> String {
        let mut modes = Modes::default();
        chunks.iter().for_each(|c| modes.feed(c));
        String::from_utf8(modes.restore()).unwrap()
    }

    #[test]
    fn a_fresh_terminal_needs_nothing_restored() {
        assert_eq!(restore_after(&[]), "");
        assert_eq!(restore_after(&[b"plain text\r\n\x1b[1;31mred\x1b[0m\x1b[?1h\x1b[?1l\x1b[?25h"]), "");
    }

    #[test]
    fn the_modes_a_tui_sets_are_restored_alternate_screen_first() {
        let tui = b"\x1b[?2004h\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1006h\x1b[?1004h\x1b[?1h\x1b[?25l\x1b[?1049h";
        assert_eq!(
            restore_after(&[tui]),
            "\x1b[?1049h\x1b[?1h\x1b[?1003h\x1b[?1006h\x1b[?1004h\x1b[?2004h\x1b[?25l",
        );
        assert_eq!(restore_after(&[b"\x1b[?47h\x1b[?9h\x1b[?1015h"]), "\x1b[?47h\x1b[?9h\x1b[?1015h");
        assert_eq!(restore_after(&[b"\x1b[?1047;1005h\x1b[?1016h"]), "\x1b[?1047h\x1b[?1016h");
    }

    #[test]
    fn later_changes_win() {
        assert_eq!(restore_after(&[b"\x1b[?1049;1000;1006;2004h", b"\x1b[?1000l"]), "\x1b[?1049h\x1b[?1006h\x1b[?2004h");
        // Resetting any tracking mode or encoding turns it off, as in xterm.js.
        assert_eq!(restore_after(&[b"\x1b[?1003h\x1b[?1000l\x1b[?1006h\x1b[?1015l"]), "");
        assert_eq!(restore_after(&[b"\x1b[?1049h\x1b[?47l\x1b[?25l\x1b[?25h"]), "");
    }

    #[test]
    fn a_sequence_split_across_chunks_is_followed() {
        let all = b"x\x1b[?1049h\x1b[?1000;1006h\x1b[?2004h\x1bc\x1b[?1002hy";
        for at in 0..=all.len() {
            let (a, b) = all.split_at(at);
            assert_eq!(restore_after(&[a, b]), "\x1b[?1002h", "split at {at}");
        }
        let mut modes = Modes::default();
        modes.feed(b"\x1b[?10");
        assert!(modes.in_sequence());
        modes.feed(b"00h");
        assert!(!modes.in_sequence());
        modes.feed(b"\x1b");
        assert!(modes.in_sequence());
    }

    #[test]
    fn a_reset_clears_them() {
        assert_eq!(restore_after(&[b"\x1b[?1049;1000;1006;2004;1;1004h\x1b[?25l", b"\x1bc"]), "");
        // A soft reset (DECSTR) shows the cursor and resets the cursor keys only.
        assert_eq!(restore_after(&[b"\x1b[?1049;1h\x1b[?25l\x1b[!p"]), "\x1b[?1049h");
    }

    #[test]
    fn other_sequences_are_not_mode_changes() {
        // DECRQM, a non-private mode (IRM), a cancelled one, other C0 inside, colons, an over-long one.
        let long = format!("\x1b[?{}1000h", "0;".repeat(40));
        let others: [&[u8]; 6] =
            [b"\x1b[?1000$p", b"\x1b[4h", b"\x1b[?10\x1800h", b"\x1b[?1:0h", long.as_bytes(), b"\x1b[>1000h"];
        for seq in others {
            assert_eq!(restore_after(&[seq]), "", "{:?}", String::from_utf8_lossy(seq));
        }
        assert_eq!(restore_after(&[b"\x1b[?20\x0704h"]), "\x1b[?2004h", "BEL runs inside a sequence");
        assert_eq!(restore_after(&[b"\x1b[?10\x1b[?2004h"]), "\x1b[?2004h", "ESC starts over");
        // 8-bit CSI is not used: 0x9b is part of UTF-8 text.
        assert_eq!(restore_after(&["\u{6db}".as_bytes(), b"?1000h"]), "");
    }
}
