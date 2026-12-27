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

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Alt {
    Left,
    Right,
}

pub fn key(code: &str, shift: bool, alt: Option<Alt>) -> Option<[u8; 8]> {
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
    // HID keyboard modifier bits. AltGr is right Alt, without Windows' synthetic Ctrl.
    let mut modifiers = match alt {
        None => 0,
        Some(Alt::Left) => 0x04,
        Some(Alt::Right) => 0x40,
    };
    if shift {
        modifiers |= 0x02;
    }
    Some([modifiers, 0, usage, 0, 0, 0, 0, 0])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shift_and_alt_keep_the_same_physical_position() {
        for (alt, bits) in [(None, 0), (Some(Alt::Left), 4), (Some(Alt::Right), 64)] {
            for (code, usage) in [
                ("KeyY", 28),
                ("KeyZ", 29),
                ("Digit2", 31),
                ("BracketLeft", 47),
                ("Semicolon", 51),
                ("Quote", 52),
                ("IntlBackslash", 100),
            ] {
                assert_eq!(key(code, false, alt), Some([bits, 0, usage, 0, 0, 0, 0, 0]));
                assert_eq!(
                    key(code, true, alt),
                    Some([bits | 2, 0, usage, 0, 0, 0, 0, 0])
                );
            }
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
    fn only_supported_physical_keys_are_forwarded() {
        for (code, usage) in [
            ("KeyA", 4),
            ("KeyZ", 29),
            ("Digit0", 39),
            ("Digit9", 38),
            ("Slash", 56),
            ("ArrowUp", 82),
        ] {
            assert_eq!(key(code, true, None), Some([2, 0, usage, 0, 0, 0, 0, 0]));
        }
        for code in ["Escape", "Tab", "MetaLeft", "ControlRight", "KeyAA", "F1"] {
            assert!(key(code, false, None).is_none());
        }
    }
    #[test]
    fn report_reads_are_neutral() {
        for (report, size) in Report::ALL.into_iter().zip([4, 13, 2, 8, 6]) {
            assert_eq!(report.idle(), vec![0; size]);
        }
    }
}
