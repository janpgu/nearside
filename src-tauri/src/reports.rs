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

    /// Whether a release report ends a pointer or touch gesture. A lifted
    /// contact is followed by an idle report, which closes the frame.
    pub fn ends_gesture(self, release: &[u8]) -> bool {
        match self {
            Self::Mouse | Self::Absolute => true,
            Self::Touch => release == self.idle(),
            Self::Consumer | Self::Keyboard => false,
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

/// Split motion into reports of at most 127 counts per axis along a straight
/// line. No motion is still one report.
pub fn motion(dx: i32, dy: i32) -> impl Iterator<Item = (i32, i32)> {
    const LIMIT: u32 = i8::MAX as u32;
    let count = i64::from(
        dx.unsigned_abs()
            .max(dy.unsigned_abs())
            .div_ceil(LIMIT)
            .max(1),
    );
    let at = move |d: i32, i: i64| (i64::from(d) * i / count) as i32;
    (0..count).map(move |i| (at(dx, i + 1) - at(dx, i), at(dy, i + 1) - at(dy, i)))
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
    fn long_motion_is_split_evenly_without_losing_counts() {
        let steps = |dx, dy| motion(dx, dy).collect::<Vec<_>>();
        assert_eq!(steps(0, 0), [(0, 0)]);
        assert_eq!(steps(-127, 127), [(-127, 127)]);
        assert_eq!(steps(-128, 1), [(-64, 0), (-64, 1)]);
        assert_eq!(steps(300, -150), [(100, -50); 3]);
        for (dx, dy) in [(1000, -7), (-381, 380), (255, 254), (3839, -2159)] {
            let steps = steps(dx, dy);
            assert!(steps.iter().all(|(x, y)| x.abs() <= 127 && y.abs() <= 127));
            let sum = steps
                .iter()
                .fold((0, 0), |sum, d| (sum.0 + d.0, sum.1 + d.1));
            assert_eq!(sum, (dx, dy));
        }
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
    fn a_touch_gesture_ends_with_the_empty_frame() {
        assert!(!Report::Touch.ends_gesture(&touch((5, 5), false)));
        assert!(Report::Touch.ends_gesture(Report::Touch.idle()));
        assert!(Report::Absolute.ends_gesture(&absolute((5, 5), false, 0)));
        assert!(Report::Mouse.ends_gesture(Report::Mouse.idle()));
        assert!(!Report::Keyboard.ends_gesture(Report::Keyboard.idle()));
        assert!(!Report::Consumer.ends_gesture(Report::Consumer.idle()));
    }
    #[test]
    fn report_reads_are_neutral() {
        for (report, size) in Report::ALL.into_iter().zip([4, 13, 2, 8, 6]) {
            assert_eq!(report.idle(), vec![0; size]);
        }
    }
}
