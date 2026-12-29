//! Operations shared by the local MCP transport and the Bluetooth worker.
use crate::{
    geometry::{Point, Rect},
    input::{Input, Mode, Output, SendError, Session},
    reports::{self, Report, Subscriptions},
    safety::Stamp,
};
use serde::{Deserialize, Serialize};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::oneshot;

#[derive(Debug, Serialize, Deserialize)]
#[serde(
    tag = "name",
    content = "arguments",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Call {
    GetStatus {},
    Screenshot {},
    Tap {
        revision: u64,
        x: u32,
        y: u32,
    },
    Swipe {
        revision: u64,
        x: u32,
        y: u32,
        end_x: u32,
        end_y: u32,
    },
    TypeText {
        text: String,
    },
    PressKey {
        code: String,
        #[serde(default)]
        shift: bool,
    },
    Home {},
    AppSwitcher {},
}

pub struct Permit {
    pub stream: u64,
    pub token: u64,
    pub control: bool,
    until: Instant,
    revoked: AtomicBool,
}

impl Permit {
    pub fn new(stream: u64, token: u64, control: bool, duration: Duration) -> Self {
        Self {
            stream,
            token,
            control,
            until: Instant::now() + duration,
            revoked: AtomicBool::new(false),
        }
    }
    pub fn remaining(&self) -> u64 {
        self.until
            .saturating_duration_since(Instant::now())
            .as_secs()
    }
    pub fn valid(&self, stream: Option<u64>, token: u64) -> bool {
        stream == Some(self.stream)
            && token == self.token
            && !self.revoked.load(Ordering::Acquire)
            && Instant::now() < self.until
    }
    pub fn revoke(&self) {
        self.revoked.store(true, Ordering::Release);
    }
}

pub struct Job {
    pub permit: Arc<Permit>,
    pub call: Call,
    pub revision: u64,
    pub done: oneshot::Sender<Result<(), &'static str>>,
}

impl Job {
    pub fn allows(&self, stamp: Stamp, current: Stamp, stream: Option<u64>) -> bool {
        stamp.same_context(current) && self.active(stream, stamp.token)
    }

    pub fn active(&self, stream: Option<u64>, token: u64) -> bool {
        self.permit.control && self.permit.valid(stream, token) && !self.done.is_closed()
    }
}

fn character(c: char) -> Option<Input> {
    let (code, shift) = match c {
        'a'..='z' | 'A'..='Z' => (
            format!("Key{}", c.to_ascii_uppercase()),
            c.is_ascii_uppercase(),
        ),
        '0'..='9' => (format!("Digit{c}"), false),
        ' ' => ("Space".into(), false),
        _ => {
            let (code, shift) = [
                ("-_", "Minus"),
                ("=+", "Equal"),
                ("[{", "BracketLeft"),
                ("]}", "BracketRight"),
                ("\\|", "Backslash"),
                (";:", "Semicolon"),
                ("'\"", "Quote"),
                ("`~", "Backquote"),
                (",<", "Comma"),
                (".>", "Period"),
                ("/?", "Slash"),
            ]
            .iter()
            .find_map(|(pair, code)| pair.find(c).map(|pos| (*code, pos == 1)))
            .or_else(|| {
                let i = ")!@#$%^&*(".find(c)?;
                Some((
                    [
                        "Digit0", "Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6",
                        "Digit7", "Digit8", "Digit9",
                    ][i],
                    true,
                ))
            })?;
            (code.to_owned(), shift)
        }
    };
    Some(Input::Key {
        code,
        shift,
        alt: None,
    })
}

pub struct Step(pub Input, pub u64);

pub fn text_steps(text: &str) -> Result<Vec<Step>, &'static str> {
    if !(1..=128).contains(&text.len()) {
        return Err("Send 1–128 printable ASCII characters.");
    }
    text.chars()
        .map(|c| {
            character(c)
                .map(|key| Step(key, 8))
                .ok_or("Only printable US ASCII is supported.")
        })
        .collect()
}

impl Call {
    pub fn plan(
        &self,
        display: &crate::control::Display,
        preview: Rect,
        session: &Session,
        available: Subscriptions,
    ) -> Result<Vec<Step>, &'static str> {
        if session.busy() {
            return Err("Finish the current gesture first.");
        }
        let has = |report: Report| available[report as usize - 1];
        match self {
            Self::Tap { revision, x, y } | Self::Swipe { revision, x, y, .. } => {
                if *revision != display.revision {
                    return Err("Display changed. Take a new screenshot.");
                }
                if session.settings.mode == Mode::Pointer {
                    return Err("Use Precise or Zoom tap for absolute gestures.");
                }
                let point = |x: u32, y: u32| {
                    let scale = |p: u32, source: i32, size: i32| {
                        if source < 2 || size < 2 || p >= source as u32 {
                            return Err("Outside screenshot.");
                        }
                        Ok((p as f64 * (size - 1) as f64 / (source - 1) as f64).round() as i32)
                    };
                    let point = Point {
                        x: preview.x + scale(x, display.width, preview.width)?,
                        y: preview.y + scale(y, display.height, preview.height)?,
                    };
                    session
                        .settings
                        .picture(preview)
                        .map(point, session.settings.orientation)
                        .ok_or("Outside active picture.")?;
                    Ok::<_, &'static str>(point)
                };
                let start = point(*x, *y)?;
                let mut steps = vec![Step(Input::Down { point: start }, 0)];
                if let Self::Swipe { end_x, end_y, .. } = self {
                    let end = point(*end_x, *end_y)?;
                    if (start.x, start.y) == (end.x, end.y) {
                        return Err("Swipe must move.");
                    }
                    for i in 1..=12 {
                        let point = Point {
                            x: start.x + (end.x - start.x) * i / 12,
                            y: start.y + (end.y - start.y) * i / 12,
                        };
                        steps.push(Step(Input::Move { point }, 16));
                    }
                }
                steps.push(Step(Input::Up, 0));
                Ok(steps)
            }
            Self::Home {} | Self::AppSwitcher {} if has(Report::Consumer) => Ok(vec![Step(
                Input::Home {
                    twice: matches!(self, Self::AppSwitcher {}),
                },
                0,
            )]),
            Self::PressKey { code, shift } if has(Report::Keyboard) => {
                reports::key(code, *shift, None).ok_or("Unsupported physical key.")?;
                Ok(vec![Step(
                    Input::Key {
                        code: code.clone(),
                        shift: *shift,
                        alt: None,
                    },
                    0,
                )])
            }
            Self::TypeText { text } if has(Report::Keyboard) => text_steps(text),
            _ => Err("Required Bluetooth report unavailable."),
        }
    }
}

pub fn execute(
    steps: Vec<Step>,
    session: &mut Session,
    out: &impl Output,
) -> Result<(), SendError> {
    for Step(input, delay) in steps {
        if delay > 0 {
            out.wait_until(out.now() + Duration::from_millis(delay));
        }
        if let Err(error) = session.handle(input, out) {
            session.pause(out)?;
            return Err(error);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{approval::View, control::Display, geometry::Ratio, input::Settings};
    use std::cell::RefCell;

    fn display() -> Display {
        Display {
            key: String::new(),
            revision: 7,
            width: 201,
            height: 401,
            view: View::Portrait,
        }
    }
    const AREA: Rect = Rect {
        x: 30,
        y: 50,
        width: 101,
        height: 201,
    };
    fn session() -> Session {
        Session::new(Default::default(), Settings::for_view(false), AREA)
    }

    #[test]
    fn screen_coordinates_follow_the_preview_and_reject_stale_or_invalid_points() {
        let mut s = session();
        let tap = |x, revision| Call::Tap {
            x,
            y: 400,
            revision,
        };
        let plan = |call: Call, s: &Session| call.plan(&display(), AREA, s, [true; 5]);
        let steps = plan(tap(200, 7), &s).unwrap();
        assert!(matches!(
            steps.as_slice(),
            [
                Step(
                    Input::Down {
                        point: Point { x: 130, y: 250 }
                    },
                    _
                ),
                Step(Input::Up, _)
            ]
        ));
        assert!(plan(tap(201, 7), &s).is_err());
        assert!(plan(tap(3, 8), &s).is_err());
        assert!(
            plan(
                Call::Swipe {
                    revision: 7,
                    x: 1,
                    y: 1,
                    end_x: 400,
                    end_y: 2
                },
                &s
            )
            .is_err()
        );
        s.settings.ratio = Ratio::Tall;
        s.remap(AREA);
        assert!(plan(tap(0, 7), &s).is_err());
        s.settings.mode = Mode::Pointer;
        assert!(plan(tap(100, 7), &s).is_err());
    }

    #[test]
    fn typing_validates_the_whole_string_and_device_before_sending() {
        let plan = |text: &str, available| {
            Call::TypeText {
                text: text.to_owned(),
            }
            .plan(&display(), AREA, &session(), available)
        };
        for invalid in ["", "hello\n", "hi💡", &"a".repeat(129)] {
            assert!(plan(invalid, [true; 5]).is_err());
        }
        assert!(plan("hello", [false; 5]).is_err());
        let printable: String = (' '..='~').collect();
        let steps = plan(&printable, [true; 5]).unwrap();
        let keys = steps
            .into_iter()
            .map(|Step(input, _)| {
                let Input::Key { code, shift, alt } = input else {
                    panic!()
                };
                reports::key(&code, shift, alt).unwrap()
            })
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(keys.len(), 95);
        assert!(
            Call::PressKey {
                code: "MetaLeft".into(),
                shift: false
            }
            .plan(&display(), AREA, &session(), [true; 5])
            .is_err()
        );
    }

    #[test]
    fn typing_stops_between_characters_on_focus_loss() {
        struct Sink(RefCell<Vec<u8>>);
        impl Output for Sink {
            fn wait(&self, _: u64) {}
            fn send(&self, _: Report, bytes: &[u8], release: bool) -> Result<(), SendError> {
                let mut log = self.0.borrow_mut();
                if !release && !log.is_empty() {
                    return Err(SendError::Interrupted);
                }
                log.push(bytes[2]);
                Ok(())
            }
        }
        let sink = Sink(RefCell::default());
        let keys = text_steps("abc").unwrap();
        assert_eq!(
            execute(keys, &mut session(), &sink),
            Err(SendError::Interrupted)
        );
        assert_eq!(*sink.0.borrow(), [4, 0]);
    }

    #[test]
    fn a_revoked_swipe_lifts_contact_without_sending_the_remaining_moves() {
        struct Sink(RefCell<Vec<bool>>);
        impl Output for Sink {
            fn wait(&self, _: u64) {}
            fn send(&self, _: Report, _: &[u8], release: bool) -> Result<(), SendError> {
                let mut log = self.0.borrow_mut();
                log.push(release);
                if log.len() > 1 && !release {
                    return Err(SendError::Interrupted);
                }
                Ok(())
            }
        }
        let mut s = session();
        let steps = Call::Swipe {
            revision: 7,
            x: 10,
            y: 15,
            end_x: 200,
            end_y: 399,
        }
        .plan(&display(), AREA, &s, [true; 5])
        .unwrap();
        let sink = Sink(RefCell::default());
        assert_eq!(execute(steps, &mut s, &sink), Err(SendError::Interrupted));
        assert_eq!(*sink.0.borrow(), [false, false, true, true]);
        assert!(!s.busy());
    }

    #[test]
    fn expired_permit_stops_existing_jobs() {
        let mut permit = Permit::new(1, 2, true, Duration::from_secs(600));
        permit.until = Instant::now();
        assert!(!permit.valid(Some(1), 2));
    }
}
