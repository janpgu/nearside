use crate::{
    geometry::{Orientation, Point, Ratio, Rect},
    reports::{self, Report},
    safety::Stamp,
};
use serde::Deserialize;
use std::time::{Duration, Instant};

// Match IceScreenTouch's single-finger timing without delaying a drag or a safety release.
const MIN_HOLD: Duration = Duration::from_millis(70);
const MIN_GAP: Duration = Duration::from_millis(25);

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub orientation: Orientation,
    pub ratio: Ratio,
    pub pointer: bool,
}

impl Settings {
    pub fn for_view(landscape: bool) -> Self {
        Self {
            orientation: if landscape {
                Orientation::TopRight
            } else {
                Orientation::Portrait
            },
            ratio: Ratio::Full,
            pointer: false,
        }
    }

    pub fn reverse(&mut self) {
        use Orientation::*;
        self.orientation = match self.orientation {
            Portrait => UpsideDown,
            UpsideDown => Portrait,
            TopLeft => TopRight,
            TopRight => TopLeft,
        };
    }

    pub fn report(self) -> Report {
        if self.pointer {
            Report::Mouse
        } else {
            Report::Touch
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Input {
    Down { point: Point },
    Move { point: Point },
    Up,
    Leave,
    Wheel { point: Point, down: bool },
    Key { code: String, shift: bool },
    Home { twice: bool },
}

enum Held {
    Mouse,
    Touch { at: (u16, u16), started: Instant },
}

pub struct Session {
    pub stamp: Stamp,
    pub settings: Settings,
    picture: Rect,
    last: Option<Point>,
    held: Option<Held>,
    last_lift: Option<Instant>,
}

#[derive(Debug, PartialEq)]
pub enum SendError {
    Interrupted,
    Transport(String),
}

pub trait Output {
    fn send(&self, report: Report, bytes: &[u8], release: bool) -> Result<(), SendError>;
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn wait_until(&self, deadline: Instant) {
        let delay = deadline.saturating_duration_since(self.now());
        if !delay.is_zero() {
            self.wait(delay.as_nanos().div_ceil(1_000_000) as u64);
        }
    }
    fn wait(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

impl Session {
    pub fn new(stamp: Stamp, settings: Settings, preview: Rect) -> Self {
        Self {
            stamp,
            settings,
            picture: preview.picture(settings.ratio, settings.orientation),
            last: None,
            held: None,
            last_lift: None,
        }
    }

    pub fn change_view(&mut self, approved: Option<Settings>, available: [bool; 4]) -> bool {
        // The worker has already lifted the old gesture before a view change.
        self.picture = Rect::default();
        self.last = None;
        let Some(settings) = approved.filter(|s| available[s.report() as usize - 1]) else {
            return false;
        };
        self.settings = settings;
        true
    }

    pub fn remap(&mut self, preview: Rect) {
        self.picture = preview.picture(self.settings.ratio, self.settings.orientation);
    }

    pub fn pause(&mut self, out: &impl Output) -> Result<(), SendError> {
        self.last = None;
        self.lift(out)
    }

    fn lift(&mut self, out: &impl Output) -> Result<(), SendError> {
        match self.held.take() {
            None => Ok(()),
            Some(Held::Mouse) => out.send(Report::Mouse, Report::Mouse.idle(), true),
            Some(Held::Touch { at, .. }) => {
                // A lifted contact retains its final position. A separate report
                // closes the frame with zero contacts, even if the lift failed.
                let lift = out.send(Report::Touch, &reports::touch(at, false), true);
                let clear = out.send(Report::Touch, Report::Touch.idle(), true);
                self.last_lift = Some(out.now());
                lift.and(clear)
            }
        }
    }

    fn contact(&mut self, out: &impl Output, at: (u16, u16)) -> Result<(), SendError> {
        if self.held.is_none()
            && let Some(lift) = self.last_lift
        {
            out.wait_until(lift + MIN_GAP);
        }
        let sent = out.send(Report::Touch, &reports::touch(at, true), false);
        if sent != Err(SendError::Interrupted) {
            let started = match self.held {
                Some(Held::Touch { started, .. }) => started,
                _ => out.now(),
            };
            self.held = Some(Held::Touch { at, started });
        }
        sent
    }

    pub fn handle(&mut self, input: Input, out: &impl Output) -> Result<(), SendError> {
        if self.picture.width < 2 || self.picture.height < 2 {
            return Err(SendError::Interrupted);
        }
        let map = |p| self.picture.map(p, self.settings.orientation);
        match input {
            Input::Down { point } if self.held.is_none() => {
                let Some(at) = map(point) else { return Ok(()) };
                self.last = Some(point);
                if self.settings.pointer {
                    let sent = out.send(Report::Mouse, &reports::mouse(0, 0, 0, true), false);
                    if sent != Err(SendError::Interrupted) {
                        self.held = Some(Held::Mouse);
                    }
                    sent?;
                } else {
                    self.contact(out, at)?;
                }
            }
            Input::Move { point } => {
                let Some(at) = map(point) else {
                    self.last = None;
                    return self.lift(out);
                };
                if self.settings.pointer {
                    if let Some(prev) = self.last.replace(point) {
                        out.send(
                            Report::Mouse,
                            &reports::mouse(
                                point.x - prev.x,
                                point.y - prev.y,
                                0,
                                self.held.is_some(),
                            ),
                            false,
                        )?;
                    }
                } else if self.held.is_some() {
                    self.contact(out, at)?;
                }
            }
            Input::Leave => self.pause(out)?,
            Input::Up => {
                if let Some(Held::Touch { started, .. }) = self.held {
                    out.wait_until(started + MIN_HOLD);
                }
                self.lift(out)?;
            }
            Input::Key { code, shift } => {
                if let Some(bytes) = reports::key(&code, shift) {
                    pulse(out, Report::Keyboard, &bytes)?;
                }
            }
            Input::Home { twice } if self.held.is_none() => {
                pulse(out, Report::Consumer, &[0x40, 0])?;
                if twice {
                    out.wait(70);
                    pulse(out, Report::Consumer, &[0x40, 0])?;
                }
            }
            Input::Wheel { point, down } if self.held.is_none() && map(point).is_some() => {
                let direction = if down { -1 } else { 1 };
                if self.settings.pointer {
                    out.send(
                        Report::Mouse,
                        &reports::mouse(0, 0, direction, false),
                        false,
                    )?;
                } else {
                    // Constrain the short swipe to the picture, even near its edges.
                    let step = self.picture.height / 40;
                    if step == 0 {
                        return Ok(());
                    }
                    let y = point.y.clamp(
                        self.picture.y + 4 * step,
                        self.picture.y + self.picture.height - 1 - 4 * step,
                    );
                    for i in -4..=4 {
                        let p = Point {
                            x: point.x,
                            y: y + i * step * direction as i32,
                        };
                        if let Some(at) = self.picture.map(p, self.settings.orientation) {
                            self.contact(out, at)?;
                            out.wait(11);
                        }
                    }
                    self.lift(out)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

fn pulse(out: &impl Output, report: Report, bytes: &[u8]) -> Result<(), SendError> {
    let press = out.send(report, bytes, false);
    if press == Err(SendError::Interrupted) {
        return press;
    }
    if press.is_ok() && report == Report::Consumer {
        out.wait(25);
    }
    let release = out.send(report, report.idle(), true);
    press.and(release)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Sink(RefCell<Vec<Vec<u8>>>);
    impl Output for Sink {
        fn send(&self, _: Report, data: &[u8], _: bool) -> Result<(), SendError> {
            self.0.borrow_mut().push(data.to_vec());
            Ok(())
        }
        fn wait(&self, _: u64) {}
    }
    fn session() -> Session {
        Session::new(
            Stamp::default(),
            Settings {
                pointer: false,
                orientation: Orientation::Portrait,
                ratio: Ratio::Full,
            },
            Rect {
                x: 0,
                y: 0,
                width: 101,
                height: 201,
            },
        )
    }
    struct TimedSink {
        now: std::cell::Cell<Instant>,
        frames: Sink,
    }
    impl Output for TimedSink {
        fn now(&self) -> Instant {
            self.now.get()
        }
        fn wait(&self, ms: u64) {
            self.now.set(self.now() + Duration::from_millis(ms));
        }
        fn send(&self, report: Report, data: &[u8], release: bool) -> Result<(), SendError> {
            assert_eq!(report, Report::Touch);
            assert_eq!(release, data[0] == 0);
            self.frames.send(report, data, release)
        }
    }

    #[test]
    fn short_taps_match_reference_frames_and_timing_without_delaying_safety_releases() {
        let start = Instant::now();
        let out = TimedSink {
            now: std::cell::Cell::new(start),
            frames: Sink::default(),
        };
        let mut s = session();
        let down = || Input::Down {
            point: Point { x: 50, y: 100 },
        };
        s.handle(down(), &out).unwrap();
        assert_eq!(out.now(), start);
        out.wait(15);
        s.handle(Input::Up, &out).unwrap();
        assert_eq!(out.now() - start, Duration::from_millis(70));
        // Independent expected bytes: contact 0 at (5000,5000), lift, no contacts.
        assert_eq!(
            *out.frames.0.borrow(),
            [
                [1, 0, 0x88, 0x13, 0x88, 0x13, 0, 0, 0, 0, 0, 0, 1],
                [0, 0, 0x88, 0x13, 0x88, 0x13, 0, 0, 0, 0, 0, 0, 1],
                [0; 13]
            ]
        );
        out.wait(10);
        s.handle(down(), &out).unwrap();
        assert_eq!(out.now() - start, Duration::from_millis(95));
        s.pause(&out).unwrap();
        assert_eq!(out.now() - start, Duration::from_millis(95));
        out.wait(250);
        s.handle(down(), &out).unwrap();
        out.wait(100);
        s.handle(Input::Up, &out).unwrap();
        assert_eq!(out.now() - start, Duration::from_millis(445));
    }

    #[test]
    fn a_failed_lift_still_clears_the_contact_and_reports_the_error() {
        struct FailLift(Sink);
        impl Output for FailLift {
            fn send(&self, report: Report, data: &[u8], release: bool) -> Result<(), SendError> {
                self.0.send(report, data, release)?;
                if release && data[12] == 1 {
                    return Err(SendError::Transport("lift failed".into()));
                }
                Ok(())
            }
        }
        let out = FailLift(Sink::default());
        let mut s = session();
        s.handle(
            Input::Down {
                point: Point { x: 50, y: 100 },
            },
            &out,
        )
        .unwrap();
        assert_eq!(
            s.pause(&out),
            Err(SendError::Transport("lift failed".into()))
        );
        s.pause(&out).unwrap();
        assert_eq!(out.0.0.borrow().len(), 3);
        assert_eq!(out.0.0.borrow()[2], [0; 13]);
    }

    #[test]
    fn drag_and_cancel_lift_once_at_last_position() {
        let mut s = session();
        let out = Sink::default();
        s.handle(
            Input::Down {
                point: Point { x: 1, y: 2 },
            },
            &out,
        )
        .unwrap();
        s.handle(
            Input::Move {
                point: Point { x: 50, y: 100 },
            },
            &out,
        )
        .unwrap();
        s.lift(&out).unwrap();
        s.handle(Input::Up, &out).unwrap();
        let frames = out.0.borrow();
        assert_eq!(frames.len(), 4);
        assert_eq!(frames[2], reports::touch((5000, 5000), false));
        assert_eq!(frames[3], [0; 13]);
    }
    #[test]
    fn pause_ends_a_drag_and_accepts_the_first_new_tap() {
        let mut s = session();
        let out = Sink::default();
        let first = Point { x: 10, y: 40 };
        let next = Point { x: 70, y: 120 };
        s.handle(Input::Down { point: first }, &out).unwrap();
        s.pause(&out).unwrap();
        s.handle(Input::Move { point: next }, &out).unwrap();
        s.handle(Input::Down { point: next }, &out).unwrap();
        s.handle(Input::Up, &out).unwrap();
        assert_eq!(
            *out.0.borrow(),
            [
                reports::touch((1000, 2000), true),
                reports::touch((1000, 2000), false),
                [0; 13],
                reports::touch((7000, 6000), true),
                reports::touch((7000, 6000), false),
                [0; 13],
            ]
        );
    }

    #[test]
    fn resize_lifts_a_drag_and_remaps_the_next_tap_without_rearming() {
        let mut s = session();
        let out = Sink::default();
        let tap = |x, y| Input::Down {
            point: Point { x, y },
        };
        s.handle(tap(50, 100), &out).unwrap();
        s.pause(&out).unwrap();
        s.remap(Rect::default());
        assert_eq!(s.handle(tap(50, 100), &out), Err(SendError::Interrupted));
        s.remap(Rect {
            x: 100,
            y: 60,
            width: 201,
            height: 401,
        });
        s.handle(tap(50, 100), &out).unwrap();
        s.handle(tap(250, 160), &out).unwrap();
        s.handle(Input::Up, &out).unwrap();
        assert_eq!(
            *out.0.borrow(),
            [
                reports::touch((5000, 5000), true),
                reports::touch((5000, 5000), false),
                [0; 13],
                reports::touch((7500, 2500), true),
                reports::touch((7500, 2500), false),
                [0; 13],
            ]
        );
    }

    #[test]
    fn interrupted_scroll_lifts_only_the_last_transmitted_position() {
        #[derive(Default)]
        struct InterruptAfterFirst {
            sink: Sink,
        }
        impl Output for InterruptAfterFirst {
            fn send(&self, report: Report, data: &[u8], release: bool) -> Result<(), SendError> {
                if !release && !self.sink.0.borrow().is_empty() {
                    return Err(SendError::Interrupted);
                }
                self.sink.send(report, data, release)
            }
            fn wait(&self, _: u64) {}
        }
        let mut s = session();
        let out = InterruptAfterFirst::default();
        let result = s.handle(
            Input::Wheel {
                point: Point { x: 50, y: 100 },
                down: true,
            },
            &out,
        );
        assert_eq!(result, Err(SendError::Interrupted));
        s.pause(&out).unwrap();
        assert_eq!(
            *out.sink.0.borrow(),
            [
                reports::touch((5000, 6000), true),
                reports::touch((5000, 6000), false),
                [0; 13],
            ]
        );
    }

    #[test]
    fn margins_ignore_input() {
        let mut s = session();
        let out = Sink::default();
        let point = Point { x: 101, y: 0 };
        s.handle(Input::Down { point }, &out).unwrap();
        s.handle(Input::Wheel { point, down: true }, &out).unwrap();
        assert!(out.0.borrow().is_empty());
    }
    #[test]
    fn wheel_scrolls_upward_with_matching_lift() {
        let mut s = session();
        let out = Sink::default();
        s.handle(
            Input::Wheel {
                point: Point { x: 50, y: 0 },
                down: true,
            },
            &out,
        )
        .unwrap();
        let frames = out.0.borrow();
        assert_eq!(frames.len(), 11);
        assert_eq!(frames[0], reports::touch((5000, 2000), true));
        assert_eq!(frames[9], reports::touch((5000, 0), false));
        assert_eq!(frames[10], [0; 13]);
    }
    #[test]
    fn double_home_has_two_releases() {
        let mut s = session();
        let out = Sink::default();
        s.handle(Input::Home { twice: true }, &out).unwrap();
        assert_eq!(*out.0.borrow(), [[64, 0], [0, 0], [64, 0], [0, 0]]);
    }

    #[test]
    fn pointer_drag_tracks_relative_motion_and_releases_on_exit() {
        let mut s = session();
        s.settings.pointer = true;
        let out = Sink::default();
        for input in [
            Input::Down {
                point: Point { x: 10, y: 30 },
            },
            Input::Move {
                point: Point { x: 12, y: 29 },
            },
            Input::Leave,
            Input::Move {
                point: Point { x: 40, y: 80 },
            },
            Input::Up,
        ] {
            s.handle(input, &out).unwrap();
        }
        assert_eq!(
            *out.0.borrow(),
            [[1, 0, 0, 0], [1, 2, 255, 0], [0, 0, 0, 0]]
        );
    }

    #[test]
    fn key_release_is_attempted_even_if_press_fails() {
        struct BrokenLink(RefCell<Vec<bool>>);
        impl Output for BrokenLink {
            fn send(&self, _: Report, _: &[u8], release: bool) -> Result<(), SendError> {
                self.0.borrow_mut().push(release);
                Err(SendError::Transport("disconnected".into()))
            }
        }
        let out = BrokenLink(RefCell::default());
        let result = session().handle(
            Input::Key {
                code: "KeyA".into(),
                shift: false,
            },
            &out,
        );
        assert!(result.is_err());
        assert_eq!(*out.0.borrow(), [false, true]);
    }
}
