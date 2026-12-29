//! Translate clipboard characters into physical keys for the phone's hardware layout.
#[cfg(windows)]
pub mod windows;

use nearside::{automation::Step, input::Input, reports::Alt};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

// Windows set 1 scan codes, in physical order. Exclude editing, navigation,
// function and keypad keys even if a layout translates one to printable text.
const ROWS: &[(u8, &[&str])] = &[
    (
        0x02,
        &[
            "Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6", "Digit7", "Digit8",
            "Digit9", "Digit0", "Minus", "Equal",
        ],
    ),
    (
        0x10,
        &[
            "KeyQ",
            "KeyW",
            "KeyE",
            "KeyR",
            "KeyT",
            "KeyY",
            "KeyU",
            "KeyI",
            "KeyO",
            "KeyP",
            "BracketLeft",
            "BracketRight",
        ],
    ),
    (
        0x1e,
        &[
            "KeyA",
            "KeyS",
            "KeyD",
            "KeyF",
            "KeyG",
            "KeyH",
            "KeyJ",
            "KeyK",
            "KeyL",
            "Semicolon",
            "Quote",
            "Backquote",
        ],
    ),
    (
        0x2b,
        &[
            "Backslash",
            "KeyZ",
            "KeyX",
            "KeyC",
            "KeyV",
            "KeyB",
            "KeyN",
            "KeyM",
            "Comma",
            "Period",
            "Slash",
        ],
    ),
    (0x39, &["Space"]),
    (0x56, &["IntlBackslash"]),
];

struct Key {
    code: &'static str,
    shift: bool,
    alt_gr: bool,
}

struct Layout(BTreeMap<char, Key>);

impl Layout {
    fn build(mut translate: impl FnMut(u8, bool, bool) -> Option<char>) -> Self {
        let mut keys = BTreeMap::new();
        // Prefer a simple key over a shifted key, and either over Option.
        for (shift, alt_gr) in [(false, false), (true, false), (false, true), (true, true)] {
            for &(start, row) in ROWS {
                for (offset, &code) in row.iter().enumerate() {
                    if let Some(c) = translate(start + offset as u8, shift, alt_gr)
                        && !c.is_control()
                        && (!c.is_whitespace() || c == ' ')
                    {
                        keys.entry(c).or_insert(Key {
                            code,
                            shift,
                            alt_gr,
                        });
                    }
                }
            }
        }
        Self(keys)
    }

    // Windows layout handles are transient and different layouts can share
    // a language. Persist the mapping's identity, never a native handle.
    fn id(&self) -> String {
        let mut hash = Sha256::new();
        for (c, key) in &self.0 {
            hash.update((*c as u32).to_le_bytes());
            hash.update(key.code);
            hash.update([key.shift as u8, key.alt_gr as u8]);
        }
        use std::fmt::Write;
        let mut id = String::with_capacity(64);
        for byte in hash.finalize() {
            write!(id, "{byte:02x}").unwrap();
        }
        id
    }

    fn steps(&self, text: &str) -> Result<Vec<Step>, &'static str> {
        if text.is_empty() || text.chars().nth(128).is_some() {
            return Err("Use up to 128 characters, or use Shared clipboard.");
        }
        text.chars()
            .map(|c| {
                let key = self
                    .0
                    .get(&c)
                    .ok_or("This layout can’t type the whole line. Use Shared clipboard.")?;
                Ok(Step(
                    Input::Key {
                        code: key.code.to_owned(),
                        shift: key.shift,
                        alt: key.alt_gr.then_some(Alt::Right),
                    },
                    8,
                ))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nearside::reports;

    fn italian() -> Layout {
        Layout::build(|scan, shift, alt_gr| match (scan, shift, alt_gr) {
            (0x1a, false, false) => Some('è'),
            (0x1a, true, false) => Some('é'),
            (0x1a, true, true) => Some('{'),
            (0x27, false, true) => Some('@'),
            (0x12, false, true) => Some('€'),
            (0x56, false, false) => Some('<'),
            (0x39, _, _) => Some(' '),
            _ => None,
        })
    }

    fn reports(layout: &Layout, text: &str) -> Vec<(u8, u8)> {
        layout
            .steps(text)
            .unwrap()
            .into_iter()
            .map(|Step(input, _)| {
                let Input::Key { code, shift, alt } = input else {
                    panic!()
                };
                let bytes = reports::key(&code, shift, alt).unwrap();
                (bytes[0], bytes[2])
            })
            .collect()
    }

    #[test]
    fn uses_physical_keys_and_right_option_for_altgr() {
        assert_eq!(
            reports(&italian(), "èé{@€< "),
            [
                (0, 47),
                (2, 47),
                (66, 47),
                (64, 51),
                (64, 8),
                (0, 100),
                (0, 44)
            ]
        );
        let german = Layout::build(|scan, shift, _| match (scan, shift) {
            (0x15, false) => Some('z'),
            (0x2c, true) => Some('Y'),
            _ => None,
        });
        assert_eq!(reports(&german, "zY"), [(0, 28), (2, 29)]);
        assert_ne!(german.id(), italian().id());
        assert_eq!(italian().id(), italian().id());
    }

    #[test]
    fn validates_the_entire_line_and_counts_characters() {
        let layout = italian();
        assert_eq!(layout.steps(&"è".repeat(128)).unwrap().len(), 128);
        for bad in ["", "è\n", "è\t", "è💡", "è\u{301}", &"è".repeat(129)] {
            assert!(layout.steps(bad).is_err());
        }
        let controls = Layout::build(|_, _, _| Some('\r'));
        assert!(controls.steps("\r").is_err());
    }

    #[test]
    fn scan_table_only_contains_distinct_supported_typing_keys() {
        let mut usages = std::collections::BTreeSet::new();
        let mut scans = std::collections::BTreeSet::new();
        for &(start, row) in ROWS {
            for (offset, code) in row.iter().enumerate() {
                let usage = reports::key(code, false, None).unwrap()[2];
                assert!(matches!(usage, 4..=39 | 44..=49 | 51..=56 | 100));
                assert!(usages.insert(usage));
                assert!(scans.insert(start + offset as u8));
            }
        }
        assert_eq!(usages.len(), 49);
    }
}
