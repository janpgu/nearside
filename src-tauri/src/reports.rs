#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Report {
    Mouse = 1,
    Touch,
    Consumer,
    Keyboard,
    Absolute,
}

pub type Subscriptions = [bool; Report::ALL.len()];

impl Report {
    pub const ALL: [Self; 5] = [
        Self::Mouse,
        Self::Touch,
        Self::Consumer,
        Self::Keyboard,
        Self::Absolute,
    ];

    pub fn idle(self) -> &'static [u8] {
        match self {
            Self::Mouse => &[0; 4],
            Self::Touch => &[0; 13],
            Self::Consumer => &[0; 2],
            Self::Keyboard => &[0; 8],
            Self::Absolute => &[0; 6],
        }
    }
}

// Report IDs are in the GATT reference descriptors, never in the payload.
pub fn touch((x, y): (u16, u16), down: bool) -> [u8; 13] {
    let [xl, xh] = x.to_le_bytes();
    let [yl, yh] = y.to_le_bytes();
    // A lift still has one contact and retains its identifier and last position.
    [down as u8, 0, xl, xh, yl, yh, 0, 0, 0, 0, 0, 0, 1]
}

pub fn absolute((x, y): (u16, u16), down: bool, wheel: i8) -> [u8; 6] {
    let [xl, xh] = x.to_le_bytes();
    let [yl, yh] = y.to_le_bytes();
    [down as u8, xl, xh, yl, yh, wheel as u8]
}

pub fn mouse(dx: i32, dy: i32, wheel: i8, down: bool) -> [u8; 4] {
    [
        down as u8,
        dx.clamp(-127, 127) as u8,
        dy.clamp(-127, 127) as u8,
        wheel as u8,
    ]
}

pub fn key(code: &str, shift: bool) -> Option<[u8; 8]> {
    let usage = match code.as_bytes() {
        [b'K', b'e', b'y', c @ b'A'..=b'Z'] => c - b'A' + 4,
        [b'D', b'i', b'g', b'i', b't', c @ b'1'..=b'9'] => c - b'1' + 30,
        b"Digit0" => 39,
        b"Enter" => 40,
        b"Backspace" => 42,
        b"Space" => 44,
        b"Minus" => 45,
        b"Equal" => 46,
        b"BracketLeft" => 47,
        b"BracketRight" => 48,
        b"Backslash" => 49,
        b"Semicolon" => 51,
        b"Quote" => 52,
        b"Backquote" => 53,
        b"Comma" => 54,
        b"Period" => 55,
        b"Slash" => 56,
        b"IntlBackslash" => 100,
        b"ArrowRight" => 79,
        b"ArrowLeft" => 80,
        b"ArrowDown" => 81,
        b"ArrowUp" => 82,
        _ => return None,
    };
    Some([if shift { 2 } else { 0 }, 0, usage, 0, 0, 0, 0, 0])
}

// Translate a single printable Windows character for an Apple US hardware
// layout. Each stroke is released separately, including the Option dead key.
pub fn character(c: char) -> Option<([u8; 8], Option<[u8; 8]>)> {
    const SHIFT: u8 = 2;
    const OPTION: u8 = 4;
    let stroke = |modifier, usage| [modifier, 0, usage, 0, 0, 0, 0, 0];
    let single = |modifier, usage| Some((stroke(modifier, usage), None));
    if c.is_ascii_alphabetic() {
        return single(
            if c.is_uppercase() { SHIFT } else { 0 },
            c.to_ascii_lowercase() as u8 - b'a' + 4,
        );
    }
    for (plain, shifted, base) in [
        ("1234567890", "!@#$%^&*()", 30),
        ("-=[]\\", "_+{}|", 45),
        (";'\x60,./", ":\"~<>?", 51),
    ] {
        for (text, modifier) in [(plain, 0), (shifted, SHIFT)] {
            if let Some(index) = text.find(c) {
                return single(modifier, base + index as u8);
            }
        }
    }
    let lower = c.to_lowercase().next()?;
    let (accent, letter) = match lower {
        ' ' => return single(0, 44),
        'ß' if c == 'ß' => return single(OPTION, 22),
        '€' => return single(OPTION | SHIFT, 31),
        '§' => return single(OPTION, 35),
        '°' => return single(OPTION | SHIFT, 37),
        '£' => return single(OPTION, 32),
        'ç' => {
            return single(
                if c.is_uppercase() {
                    OPTION | SHIFT
                } else {
                    OPTION
                },
                6,
            );
        }
        'ä' => (24, b'a'),
        'ö' => (24, b'o'),
        'ü' => (24, b'u'),
        'é' => (8, b'e'),
        'á' => (8, b'a'),
        'í' => (8, b'i'),
        'ó' => (8, b'o'),
        'ú' => (8, b'u'),
        'è' => (53, b'e'),
        'à' => (53, b'a'),
        'ù' => (53, b'u'),
        'â' => (12, b'a'),
        'ê' => (12, b'e'),
        'î' => (12, b'i'),
        'ô' => (12, b'o'),
        'û' => (12, b'u'),
        _ => return None,
    };
    Some((
        stroke(OPTION, accent),
        Some(stroke(
            if c.is_uppercase() { SHIFT } else { 0 },
            letter - b'a' + 4,
        )),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn translated_characters_cover_qwertz_symbols_and_accents() {
        for c in ' '..='~' {
            assert!(character(c).is_some(), "{c}");
        }
        for (c, modifier, usage) in [
            ('z', 0, 29),
            ('Y', 2, 28),
            ('@', 2, 31),
            ('ß', 4, 22),
            ('€', 6, 31),
            ('ç', 4, 6),
            ('{', 2, 47),
            ('>', 2, 55),
        ] {
            assert_eq!(
                character(c),
                Some(([modifier, 0, usage, 0, 0, 0, 0, 0], None))
            );
        }
        for (c, accent, modifier, usage) in [
            ('Ü', 24, 2, 24),
            ('ä', 24, 0, 4),
            ('é', 8, 0, 8),
            ('à', 53, 0, 4),
        ] {
            assert_eq!(
                character(c),
                Some((
                    [4, 0, accent, 0, 0, 0, 0, 0],
                    Some([modifier, 0, usage, 0, 0, 0, 0, 0])
                ))
            );
        }
        for c in ['\n', '\t', '😅'] {
            assert!(character(c).is_none());
        }
    }
    #[test]
    fn contact_lifts_in_place() {
        let press = touch((5000, 10000), true);
        assert_eq!(press, [1, 0, 136, 19, 16, 39, 0, 0, 0, 0, 0, 0, 1]);
        let release = touch((5000, 10000), false);
        assert_eq!(release[0], 0);
        assert_eq!(release[1..], press[1..]);
    }
    #[test]
    fn relative_motion_saturates() {
        assert_eq!(mouse(-300, 350, -1, true), [1, 129, 127, 255]);
    }
    #[test]
    fn only_supported_us_keys_are_forwarded() {
        for (code, usage) in [
            ("KeyA", 4),
            ("KeyZ", 29),
            ("Digit0", 39),
            ("Digit9", 38),
            ("Slash", 56),
            ("ArrowUp", 82),
        ] {
            assert_eq!(key(code, true), Some([2, 0, usage, 0, 0, 0, 0, 0]));
        }
        for code in ["Escape", "Tab", "MetaLeft", "ControlRight", "KeyAA", "F1"] {
            assert!(key(code, false).is_none());
        }
    }
    #[test]
    fn report_reads_are_neutral() {
        for (report, size) in Report::ALL.into_iter().zip([4, 13, 2, 8, 6]) {
            assert_eq!(report.idle(), vec![0; size]);
        }
    }
}
