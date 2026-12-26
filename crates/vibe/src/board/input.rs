//! The bytes of a terminal in raw mode, as keys of the screen.
use std::time::Duration;

use super::view::Key;

/// How long an unfinished sequence waits for its rest. A lone `ESC` is then the Escape key;
/// anything longer is dropped.
const ESCAPE: Duration = Duration::from_millis(50);
/// How long a paste may pause before its end is given up, so that keys work again.
const PASTE: Duration = Duration::from_secs(1);
/// What a terminal writes after pasted text.
const PASTE_END: &[u8] = b"\x1b[201~";
/// No sequence of a key is longer.
const LONGEST: usize = 32;

/// Reads keys out of what stdin gives, one read after the other.
#[derive(Default)]
pub(super) struct Keys {
    /// What is not yet a whole key.
    pending: Vec<u8>,
    /// Whether the input is pasted text, which presses no key.
    pasting: bool,
    /// Whether the input is the rest of an overlong sequence, which presses no key either.
    skipping: bool,
}

impl Keys {
    /// The keys that are complete with `input`.
    pub(super) fn feed(&mut self, input: &[u8]) -> Vec<Key> {
        self.pending.extend_from_slice(input);
        let mut keys = Vec::new();
        loop {
            if self.pasting {
                let end = (self.pending.windows(PASTE_END.len())).position(|w| w == PASTE_END);
                let Some(end) = end else {
                    // The last bytes can be the start of the end.
                    let keep = self.pending.len().min(PASTE_END.len() - 1);
                    self.pending.drain(..self.pending.len() - keep);
                    break;
                };
                self.pending.drain(..end + PASTE_END.len());
                self.pasting = false;
                continue;
            }
            if self.skipping {
                let Some(end) = self.pending.iter().position(ends_sequence) else {
                    self.pending.clear();
                    break;
                };
                // A control byte that breaks the sequence off stays, as a key of its own.
                let name = usize::from(self.pending[end] >= 0x20);
                self.pending.drain(..end + name);
                self.skipping = false;
                continue;
            }
            let (length, key) = match *self.pending.as_slice() {
                [] | [0x1b] => break,
                [0x1b, b'[' | b'O', ref sequence @ ..] => {
                    // Parameters, then one byte from `@` to `~` that names the key. A control
                    // byte breaks the sequence off and is a key of its own.
                    let end = sequence.iter().position(ends_sequence);
                    let Some(end) = end else {
                        if sequence.len() > LONGEST {
                            self.pending.clear();
                            self.skipping = true;
                        }
                        break;
                    };
                    let (parameters, name) = (&sequence[..end], sequence[end]);
                    if name < 0x20 {
                        (end + 2, None)
                    } else {
                        self.pasting = (parameters, name) == (b"200", b'~');
                        (end + 3, special(parameters, name))
                    }
                }
                [first, ..] => (1, plain(first)),
            };
            self.pending.drain(..length);
            keys.extend(key);
        }
        keys
    }

    /// How long to wait for more input before [`Keys::idle`] is due, when something is open.
    pub(super) fn waits(&self) -> Option<Duration> {
        if self.pasting {
            Some(PASTE)
        } else {
            (self.skipping || !self.pending.is_empty()).then_some(ESCAPE)
        }
    }

    /// No input came for that long.
    pub(super) fn idle(&mut self) -> Option<Key> {
        let escape = !self.pasting && self.pending == [0x1b];
        self.pending.clear();
        self.pasting = false;
        self.skipping = false;
        escape.then_some(Key::Back)
    }
}

/// Whether `byte` ends a sequence: its name, or a control byte that breaks it off.
fn ends_sequence(byte: &u8) -> bool {
    *byte < 0x20 || (0x40..=0x7e).contains(byte)
}

/// The key of one byte. An `ESC` that starts no sequence is the Escape key.
fn plain(byte: u8) -> Option<Key> {
    match byte {
        0x1b => Some(Key::Back),
        b'\r' | b'\n' => Some(Key::Open),
        b'q' | 0x03 => Some(Key::Quit),
        b'j' => Some(Key::Down),
        b'k' => Some(Key::Up),
        b'a' => Some(Key::ToggleIdle),
        b'r' => Some(Key::Refresh),
        b'?' => Some(Key::Help),
        _ => None,
    }
}

/// The key of the sequence `ESC [ <parameters> <name>`.
fn special(parameters: &[u8], name: u8) -> Option<Key> {
    match (name, parameters) {
        (b'A', _) => Some(Key::Up),
        (b'B', _) => Some(Key::Down),
        (b'H', _) | (b'~', b"1" | b"7") => Some(Key::Home),
        (b'F', _) | (b'~', b"4" | b"8") => Some(Key::End),
        (b'~', b"5") => Some(Key::PageUp),
        (b'~', b"6") => Some(Key::PageDown),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::Key::*;
    use super::*;

    fn read(chunks: &[&[u8]]) -> Vec<Key> {
        let mut keys = Keys::default();
        chunks.iter().flat_map(|chunk| keys.feed(chunk)).collect()
    }

    #[test]
    fn terminal_bytes_become_keys() {
        assert_eq!(
            read(&[b"jkar?q\r\n\x03"]),
            [Down, Up, ToggleIdle, Refresh, Help, Quit, Open, Open, Quit]
        );
        assert_eq!(
            read(&[b"\x1b[A\x1b[B\x1bOA\x1b[1;5B"]),
            [Up, Down, Up, Down]
        );
        assert_eq!(
            read(&[b"\x1b[5~\x1b[6~\x1b[H\x1b[F\x1b[1~\x1b[4~\x1bOH\x1bOF"]),
            [PageUp, PageDown, Home, End, Home, End, Home, End]
        );
        assert_eq!(read(&[b"\x1bq"]), [Back, Quit]);
        assert_eq!(read(&[b"\x1b\x1b[B"]), [Back, Down]);
        // Other keys and other sequences are not keys of the screen.
        assert_eq!(read(&[b"xz \x1b[3~\x1b[Z"]), []);
    }

    #[test]
    fn a_sequence_split_between_two_reads_is_one_key() {
        for sequence in [&b"\x1b[A"[..], b"\x1bOH", b"\x1b[5~", b"\x1b[1;5B"] {
            let whole = read(&[sequence]);
            assert_eq!(whole.len(), 1);
            for at in 1..sequence.len() {
                let (first, rest) = sequence.split_at(at);
                assert_eq!(read(&[first, rest]), whole, "{sequence:?} at {at}");
            }
        }
    }

    #[test]
    fn a_lone_escape_is_back_after_a_pause() {
        let mut keys = Keys::default();
        assert_eq!(keys.feed(b"\x1b"), []);
        assert_eq!(keys.waits(), Some(Duration::from_millis(50)));
        assert_eq!(keys.idle(), Some(Back));
        assert_eq!((keys.waits(), keys.idle()), (None, None));
        assert_eq!(keys.feed(b"q"), [Quit]);
        // The start of a longer sequence is not the Escape key.
        assert_eq!(keys.feed(b"\x1b["), []);
        assert_eq!(keys.feed(b"B"), [Down]);
    }

    #[test]
    fn an_unfinished_sequence_is_dropped_after_a_pause() {
        for start in [&b"\x1b["[..], b"\x1bO", b"\x1b[1;"] {
            let mut keys = Keys::default();
            assert_eq!(keys.feed(start), []);
            assert_eq!(keys.waits(), Some(Duration::from_millis(50)), "{start:?}");
            assert_eq!(keys.idle(), None);
            assert_eq!(keys.feed(b"q"), [Quit], "{start:?}");
        }
    }

    #[test]
    fn a_control_byte_ends_an_unfinished_sequence_and_counts() {
        for start in [&b"\x1b["[..], b"\x1bO", b"\x1b[1;"] {
            for (byte, want) in [
                (&b"\x03"[..], vec![Quit]),
                (b"\r", vec![Open]),
                (b"\x1b[A", vec![Up]),
            ] {
                assert_eq!(read(&[start, byte]), want, "{start:?} {byte:?}");
            }
        }
    }

    #[test]
    fn the_rest_of_an_overlong_sequence_presses_no_key() {
        for start in [&b"\x1b["[..], b"\x1bO"] {
            let long = [start, &[b'1'; LONGEST + 1]].concat();
            assert_eq!(read(&[&long, b"1q", b"j"]), [Down], "{start:?}");
            assert_eq!(read(&[&long, b"11", b"q~j"]), [Down], "{start:?}");
        }
    }

    #[test]
    fn a_control_byte_or_a_pause_ends_an_overlong_sequence() {
        let long = [&b"\x1b["[..], &[b'1'; LONGEST + 1]].concat();
        assert_eq!(read(&[&long, b"11\x03"]), [Quit]);
        assert_eq!(read(&[&long, b"\x1b[A"]), [Up]);
        let mut keys = Keys::default();
        assert_eq!(keys.feed(&long), []);
        assert_eq!(keys.waits(), Some(Duration::from_millis(50)));
        assert_eq!(keys.idle(), None);
        assert_eq!(keys.feed(b"q"), [Quit]);
    }

    #[test]
    fn pasted_text_presses_no_key() {
        let paste = b"\x1b[200~q\x03jj\x1b[A\x1b[201~";
        assert_eq!(read(&[paste]), []);
        assert_eq!(read(&[paste, b"k"]), [Up]);
        for at in 1..paste.len() {
            let (first, rest) = paste.split_at(at);
            assert_eq!(read(&[first, rest, b"j"]), [Down], "split at {at}");
        }
    }

    #[test]
    fn a_paste_without_an_end_is_given_up_after_a_pause() {
        let mut keys = Keys::default();
        assert_eq!(keys.feed(b"\x1b[200~abc"), []);
        assert_eq!(keys.waits(), Some(Duration::from_secs(1)));
        assert_eq!(keys.idle(), None);
        assert_eq!(keys.feed(b"q"), [Quit]);
    }
}
