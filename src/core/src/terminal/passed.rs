//! What is known of the bytes that a terminal no longer keeps: the private modes that they left set or reset, and the
//! escape sequence that they left unfinished. It knows no mode, and is no emulator.

const ESC: u8 = 0x1b;

/// The most modes remembered, the last ones that changed. Programs use some tens of them.
const MODES: usize = 64;

/// The most bytes kept of a sequence that is not finished. Only one that holds a text, such as an image, is longer: its
/// content is then lost, and still not shown.
const BEGUN: usize = 4096;

/// What the bytes read so far left behind them.
#[derive(Default)]
pub(super) struct Passed {
    /// Each private mode with its last state, `true` when it is set, the last that changed at the end.
    modes: Vec<(u16, bool)>,
    /// The escape sequence under way, from its `ESC`: empty outside of one.
    begun: Vec<u8>,
}

impl Passed {
    /// Reads the next byte that is no longer kept.
    pub(super) fn add(&mut self, byte: u8) {
        let mut second = self.begun.get(1).copied();

        // A text ends with `ESC \`. Any other byte after the `ESC` is the second one of a new sequence.
        if is_text(second) && self.begun.last() == Some(&ESC) {
            self.begun.truncate(1);
            second = None;

            if byte == b'\\' {
                return self.begun.clear();
            }
        }

        match byte {
            ESC if is_text(second) => self.push(byte),
            ESC => self.begun = vec![ESC],
            _ if self.begun.is_empty() => {}
            // `CAN` and `SUB` give up a sequence, and `BEL` ends a text that `ESC ]` begins.
            0x18 | 0x1a => self.begun.clear(),
            0x07 if second == Some(b']') => self.begun.clear(),
            _ if is_text(second) => self.push(byte),
            // Another control, such as a line feed, acts at once, and the sequence goes on.
            0..0x20 => {}
            b'@'..=b'~' if second == Some(b'[') => {
                self.set(byte);
                self.begun.clear();
            }
            _ if second == Some(b'[') => self.push(byte),
            b'[' if second.is_none() => self.push(byte),
            _ if second.is_none() && is_text(Some(byte)) => self.push(byte),
            // Such as the `(` of `ESC ( B`.
            b' '..=b'/' => self.push(byte),
            _ => {
                // `ESC c` resets the terminal.
                if second.is_none() && byte == b'c' {
                    self.modes.clear();
                }

                self.begun.clear();
            }
        }
    }

    /// What puts a screen that was reset in the state where the bytes read so far leave it, but for what it shows: to
    /// write before the byte that follows them.
    pub(super) fn restore(&self) -> Vec<u8> {
        let modes = self.modes.iter().flat_map(|(mode, is_set)| {
            format!("\x1b[?{mode}{}", if *is_set { 'h' } else { 'l' }).into_bytes()
        });

        modes.chain(self.begun.iter().copied()).collect()
    }

    fn push(&mut self, byte: u8) {
        if self.begun.len() == BEGUN {
            // Its first two bytes say that what follows is not to be shown.
            self.begun.truncate(2);
        }

        self.begun.push(byte);
    }

    /// Remembers the modes of `ESC [ ? <mode> ; … h`, or `l`, when the sequence that `last` ends is one.
    fn set(&mut self, last: u8) {
        let Some(modes) = self.begun.strip_prefix(b"\x1b[?") else {
            return;
        };
        let is_set = match last {
            b'h' => true,
            b'l' => false,
            _ => return,
        };

        for mode in modes.split(|byte| *byte == b';') {
            let Some(mode) = str::from_utf8(mode).ok().and_then(|mode| mode.parse().ok()) else {
                continue;
            };

            self.modes.retain(|(known, _)| *known != mode);

            if self.modes.len() == MODES {
                self.modes.remove(0);
            }

            self.modes.push((mode, is_set));
        }
    }
}

/// Whether a sequence with this second byte holds a text, up to a byte of its own that ends it.
fn is_text(second: Option<u8>) -> bool {
    matches!(second, Some(b']' | b'P' | b'X' | b'^' | b'_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn restored(bytes: &[u8]) -> String {
        let mut passed = Passed::default();

        for byte in bytes {
            passed.add(*byte);
        }

        String::from_utf8_lossy(&passed.restore()).into_owned()
    }

    #[test]
    fn a_cut_anywhere_gives_the_modes_then_the_sequence_that_it_cuts() {
        // Each with the modes after it.
        let parts = [
            ("h[?7h é\r\n", ""),
            ("\x1b[?1049h", "\x1b[?1049h"),
            ("\x1b[?25;2004l", "\x1b[?1049h\x1b[?25l\x1b[?2004l"),
            // No private mode is in these.
            ("\x1b[1;38;5;4m", "\x1b[?1049h\x1b[?25l\x1b[?2004l"),
            ("\x1b[4h", "\x1b[?1049h\x1b[?25l\x1b[?2004l"),
            ("\x1b[?6$p", "\x1b[?1049h\x1b[?25l\x1b[?2004l"),
            ("\x1b(B", "\x1b[?1049h\x1b[?25l\x1b[?2004l"),
            ("\x1b7", "\x1b[?1049h\x1b[?25l\x1b[?2004l"),
            ("\x1b]0;c [?7h\x07", "\x1b[?1049h\x1b[?25l\x1b[?2004l"),
            ("\x1b]8;;http://a\x1b\\", "\x1b[?1049h\x1b[?25l\x1b[?2004l"),
            ("\x1bPq#0\x07c\n\x1b\\", "\x1b[?1049h\x1b[?25l\x1b[?2004l"),
            ("\x1b[?2004h", "\x1b[?1049h\x1b[?25l\x1b[?2004h"),
            ("\x1b[?1049l", "\x1b[?25l\x1b[?2004h\x1b[?1049l"),
            ("\x1bc", ""),
            ("c\x1b[?1h", "\x1b[?1h"),
        ];
        let mut before = String::new();
        let mut modes = "";

        for (part, after) in parts {
            for cut in 1..part.len() {
                let bytes = [before.as_bytes(), &part.as_bytes()[..cut]].concat();
                let begun = part.find('\x1b').and_then(|begins| part.get(begins..cut));

                assert_eq!(
                    restored(&bytes),
                    format!("{modes}{}", begun.unwrap_or_default()),
                    "{part:?} cut at {cut}"
                );
            }

            before += part;
            modes = after;
            assert_eq!(restored(before.as_bytes()), modes, "after {part:?}");
        }
    }

    #[test]
    fn a_sequence_given_up_sets_nothing() {
        assert_eq!(restored(b"\x1b[?1\x18h"), "");
        assert_eq!(restored(b"\x1b[?1\x1b[?2h"), "\x1b[?2h");
        assert_eq!(restored(b"\x1b]0;title\x1b[?2h"), "\x1b[?2h");
        // A control in it gives up nothing.
        assert_eq!(restored(b"\x1b[?1\r2h"), "\x1b[?12h");
    }

    #[test]
    fn what_is_remembered_is_bounded() {
        let modes: String = (0..=u16::MAX)
            .map(|mode| format!("\x1b[?{mode}h"))
            .collect();
        let last = restored(modes.as_bytes());

        assert_eq!(last.matches('h').count(), MODES);
        assert!(last.ends_with("\x1b[?65534h\x1b[?65535h"));

        let image = ["\x1bP", &"a".repeat(100_000)].concat();
        let begun = restored(image.as_bytes());

        assert!(begun.starts_with("\x1bPa") && begun.len() <= BEGUN);
        assert_eq!(restored([&image, "\x1b\\"].concat().as_bytes()), "");
    }
}
