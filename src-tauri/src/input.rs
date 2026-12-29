use crate::{
    geometry::{Orientation, Point, Ratio, Rect},
    reports::{self, Alt, Report, Subscriptions},
    safety::Stamp,
};
use serde::Deserialize;
use std::time::{Duration, Instant};

// Match IceScreenTouch's single-finger timing without delaying a drag or a safety release.
const MIN_HOLD: Duration = Duration::from_millis(70);
const MIN_GAP: Duration = Duration::from_millis(25);
// One pointer move covers about 1,000 pixels at most, so that a release never
// waits behind an unbounded run of reports.
const MAX_MOTION: usize = 8;
// A normal release can finish a capped move. Never start another report
// after this budget, even if a slow notification used the rest of it.
const FINISH_DRAG: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Touch,
    Pointer,
    Precise,
}

// Read saved 0.4.x pointer booleans. New approvals always use a named mode.
fn read_mode<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Mode, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Named(Mode),
        Pointer(bool),
    }
    Ok(match Stored::deserialize(d)? {
        Stored::Named(mode) => mode,
        Stored::Pointer(true) => Mode::Pointer,
        Stored::Pointer(false) => Mode::Touch,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub orientation: Orientation,
    pub ratio: Ratio,
    #[serde(alias = "pointer", deserialize_with = "read_mode")]
    pub mode: Mode,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub correct_triple_travel: bool,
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
            mode: Mode::Touch,
            correct_triple_travel: false,
        }
    }

    pub fn reverse(&mut self) {
        use Orientation::*;
        if self.mode == Mode::Precise {
            self.orientation = match self.orientation {
                Portrait => TopLeft,
                TopLeft => UpsideDown,
                UpsideDown => TopRight,
                TopRight => Portrait,
            };
            return;
        }
        self.orientation = match self.orientation {
            Portrait => UpsideDown,
            UpsideDown => Portrait,
            TopLeft => TopRight,
            TopRight => TopLeft,
        };
    }

    pub fn supported(self, available: Subscriptions) -> bool {
        let has = |report: Report| available[report as usize - 1];
        match self.mode {
            Mode::Touch => has(Report::Touch),
            Mode::Pointer => has(Report::Mouse),
            Mode::Precise => has(Report::Absolute),
        }
    }

    pub(crate) fn picture(self, preview: Rect) -> Rect {
        // Pointer rotation corrects the device axes, independently of the visible frame.
        let orientation = if self.mode == Mode::Precise {
            if preview.width > preview.height {
                Orientation::TopLeft
            } else {
                Orientation::Portrait
            }
        } else {
            self.orientation
        };
        preview.picture(self.ratio, orientation)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SideAction {
    Home,
    Switcher,
    Back,
    Forward,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Input {
    Side {
        point: Point,
        action: SideAction,
    },
    Down {
        point: Point,
    },
    Move {
        point: Point,
    },
    Up,
    Leave,
    Swipe {
        point: Point,
        right: bool,
    },
    Wheel {
        point: Point,
        down: bool,
    },
    Key {
        code: String,
        shift: bool,
        alt: Option<Alt>,
    },
    Home {
        twice: bool,
    },
    PasteWindows {
        layout: Option<String>,
        #[serde(skip)]
        sequence: u32,
    },
    Edit {
        paste: bool,
    },
}

enum Held {
    Mouse { started: Instant, target: Point },
    Absolute { at: (u16, u16), started: Instant },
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
            picture: settings.picture(preview),
            last: None,
            held: None,
            last_lift: None,
        }
    }

    pub fn change_view(&mut self, approved: Option<Settings>, available: Subscriptions) -> bool {
        // The worker has already lifted the old gesture before a view change.
        self.picture = Rect::default();
        self.last = None;
        let Some(settings) = approved.filter(|s| s.supported(available)) else {
            return false;
        };
        self.settings = settings;
        true
    }

    /// Manual input must come from this session and its current focus period.
    pub fn accepts(&self, stamp: Stamp, token: u64) -> bool {
        token == stamp.token && stamp == self.stamp
    }

    pub fn busy(&self) -> bool {
        self.held.is_some()
    }

    pub fn idle_pointer(&self) -> Option<Rect> {
        (self.settings.mode == Mode::Precise && self.held.is_none()).then_some(self.picture)
    }

    pub fn remap(&mut self, preview: Rect) {
        self.picture = self.settings.picture(preview);
    }

    pub fn pause(&mut self, out: &impl Output) -> Result<(), SendError> {
        self.last = None;
        self.lift(out)
    }

    fn finish_drag(&mut self, out: &impl Output, target: Point) -> Result<(), SendError> {
        // Hover starts at the release point even if we run out of time.
        let Some(last) = self.last.replace(target) else {
            return Ok(());
        };
        let (dx, dy) = (target.x - last.x, target.y - last.y);
        if (dx, dy) == (0, 0) {
            return Ok(());
        }
        let deadline = out.now() + FINISH_DRAG;
        for (x, y) in reports::motion(dx, dy) {
            if out.now() >= deadline {
                break;
            }
            out.send(Report::Mouse, &reports::mouse(x, y, 0, true), false)?;
        }
        Ok(())
    }

    fn lift(&mut self, out: &impl Output) -> Result<(), SendError> {
        match self.held.take() {
            None => Ok(()),
            Some(Held::Mouse { .. }) => release_report(out, Report::Mouse, Report::Mouse.idle()),
            Some(Held::Absolute { at, .. }) => {
                release_report(out, Report::Absolute, &reports::absolute(at, false, 0))
            }
            Some(Held::Touch { at, .. }) => {
                // A lifted contact retains its final position. A separate report
                // closes the frame with zero contacts, even if the lift failed.
                let lift = out.send(Report::Touch, &reports::touch(at, false), true);
                let clear = release_report(out, Report::Touch, Report::Touch.idle());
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
        let precise = self.settings.mode == Mode::Precise;
        let map = |p| {
            if precise {
                // Some displays reach both edges after one third of the
                // advertised absolute range. Keep hit testing in preview pixels.
                let max = if self.settings.correct_triple_travel {
                    32767 / 3
                } else {
                    32767
                };
                self.picture.map_range(p, self.settings.orientation, max)
            } else {
                self.picture.map(p, self.settings.orientation)
            }
        };
        match input {
            Input::Down { point } if self.held.is_none() => {
                let Some(at) = map(point) else { return Ok(()) };
                self.last = Some(point);
                match self.settings.mode {
                    Mode::Touch => self.contact(out, at)?,
                    Mode::Precise => {
                        // A button belongs to its own mouse report. Press and release
                        // on the same device that moved the AssistiveTouch pointer.
                        aim(out, at)?;
                        let sent =
                            out.send(Report::Absolute, &reports::absolute(at, true, 0), false);
                        if sent != Err(SendError::Interrupted) {
                            self.held = Some(Held::Absolute {
                                at,
                                started: out.now(),
                            });
                        }
                        sent?;
                    }
                    Mode::Pointer => {
                        let sent = out.send(Report::Mouse, &reports::mouse(0, 0, 0, true), false);
                        if sent != Err(SendError::Interrupted) {
                            self.held = Some(Held::Mouse {
                                started: out.now(),
                                target: point,
                            });
                        }
                        sent?;
                    }
                }
            }
            Input::Move { point } => {
                let Some(at) = map(point) else {
                    self.last = None;
                    return self.lift(out);
                };
                if precise {
                    let down = matches!(self.held, Some(Held::Absolute { .. }));
                    out.send(Report::Absolute, &reports::absolute(at, down, 0), false)?;
                    if let Some(Held::Absolute { at: last, .. }) = &mut self.held {
                        *last = at;
                    }
                } else if self.settings.mode == Mode::Pointer {
                    let Some(mut last) = self.last else {
                        self.last = Some(point);
                        return Ok(());
                    };
                    let down = self.held.is_some();
                    let steps = reports::motion(point.x - last.x, point.y - last.y);
                    for (dx, dy) in steps.take(MAX_MOTION) {
                        // The transport checks focus and the stamp before each report.
                        out.send(Report::Mouse, &reports::mouse(dx, dy, 0, down), false)?;
                        // The next move picks up whatever this one did not cover.
                        last.x += dx;
                        last.y += dy;
                        self.last = Some(last);
                    }
                    if let Some(Held::Mouse { target, .. }) = &mut self.held {
                        *target = point;
                    }
                } else if self.held.is_some() {
                    self.contact(out, at)?;
                }
            }
            Input::Leave => self.pause(out)?,
            Input::Up => {
                match self.held {
                    Some(Held::Touch { started, .. }) => out.wait_until(started + MIN_HOLD),
                    Some(Held::Mouse { started, target }) => {
                        let motion = self.finish_drag(out, target);
                        if motion.is_ok() {
                            out.wait_until(started + Duration::from_millis(80));
                        }
                        // A failed or interrupted move must still release the button.
                        return self.lift(out).and(motion);
                    }
                    Some(Held::Absolute { started, .. }) => {
                        out.wait_until(started + Duration::from_millis(80))
                    }
                    _ => {}
                }
                self.lift(out)?;
            }
            Input::Key { code, shift, alt } => {
                if let Some(bytes) = reports::key(&code, shift, alt) {
                    pulse(out, Report::Keyboard, &bytes)?;
                }
            }
            Input::Edit { paste: true } if self.held.is_none() => paste(out)?,
            Input::Edit { paste: false } if self.held.is_none() => {
                pulse(out, Report::Keyboard, &[8, 0, 6, 0, 0, 0, 0, 0])?;
            }
            Input::Side { point, action } if self.held.is_none() && map(point).is_some() => {
                let command = match action {
                    SideAction::Home | SideAction::Switcher => Input::Home {
                        twice: matches!(action, SideAction::Switcher),
                    },
                    SideAction::Back | SideAction::Forward => {
                        let right = matches!(action, SideAction::Back);
                        // Swipe clamps the midpoint so the first press lands at the edge.
                        let x = self.picture.x + if right { 0 } else { self.picture.width - 1 };
                        Input::Swipe {
                            point: Point {
                                x,
                                y: self.picture.y + self.picture.height / 2,
                            },
                            right,
                        }
                    }
                };
                self.handle(command, out)?;
            }
            Input::Home { twice } if self.held.is_none() => {
                pulse(out, Report::Consumer, &[0x40, 0])?;
                if twice {
                    out.wait(70);
                    pulse(out, Report::Consumer, &[0x40, 0])?;
                }
            }
            Input::Swipe { point, right }
                if self.held.is_none() && self.settings.mode != Mode::Pointer =>
            {
                let step = self.picture.width / 25;
                if map(point).is_none() || step == 0 {
                    return Ok(());
                }
                let middle = point.x.clamp(
                    self.picture.x + 5 * step,
                    self.picture.x + self.picture.width - 1 - 5 * step,
                );
                let offset = if right { step } else { -step };
                let at = |i| Point {
                    x: middle + i * offset,
                    y: point.y,
                };
                self.handle(Input::Down { point: at(-5) }, out)?;
                for i in -4..=5 {
                    out.wait(12);
                    self.handle(Input::Move { point: at(i) }, out)?;
                }
                self.handle(Input::Up, out)?;
            }
            Input::Wheel { point, down } if self.held.is_none() => {
                let Some(at) = map(point) else { return Ok(()) };
                let direction = if down { -1 } else { 1 };
                if precise {
                    // AssistiveTouch on the Duo scrolls the opposite way to the
                    // Windows wheel convention used by the relative mouse.
                    out.send(
                        Report::Absolute,
                        &reports::absolute(at, false, -direction),
                        false,
                    )?;
                } else if self.settings.mode == Mode::Pointer {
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

// Retry only a failed release. The transport rechecks the paired target and
// subscription revision on each attempt. A press must never be replayed.
fn release_report(out: &impl Output, report: Report, bytes: &[u8]) -> Result<(), SendError> {
    match out.send(report, bytes, true) {
        Err(SendError::Transport(_)) => out.send(report, bytes, true),
        result => result,
    }
}

fn aim(out: &impl Output, at: (u16, u16)) -> Result<(), SendError> {
    out.send(Report::Absolute, &reports::absolute(at, false, 0), false)?;
    out.wait_until(out.now() + Duration::from_millis(60));
    Ok(())
}

// A user pressing Ctrl+V on Windows maps to a physical Command-V chord.
// Keep every non-neutral report focus-gated, including the release of V.
fn paste(out: &impl Output) -> Result<(), SendError> {
    const COMMAND: [u8; 8] = [8, 0, 0, 0, 0, 0, 0, 0];
    const COMMAND_V: [u8; 8] = [8, 0, 25, 0, 0, 0, 0, 0];
    let report = Report::Keyboard;
    let mut result = out.send(report, &COMMAND, false);
    if result == Err(SendError::Interrupted) {
        return result;
    }
    for (delay, keys) in [(30, COMMAND_V), (40, COMMAND)] {
        if result.is_err() {
            break;
        }
        out.wait_until(out.now() + Duration::from_millis(delay));
        result = out.send(report, &keys, false);
    }
    if result.is_ok() {
        out.wait_until(out.now() + Duration::from_millis(25));
    }
    let release = release_report(out, report, report.idle());
    release.and(result)
}

fn pulse(out: &impl Output, report: Report, bytes: &[u8]) -> Result<(), SendError> {
    let press = out.send(report, bytes, false);
    if press == Err(SendError::Interrupted) {
        return press;
    }
    if press.is_ok() && report == Report::Consumer {
        out.wait(25);
    }
    let release = release_report(out, report, report.idle());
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
            Settings::for_view(false),
            Rect {
                x: 0,
                y: 0,
                width: 101,
                height: 201,
            },
        )
    }
    #[derive(Debug, PartialEq)]
    enum Event {
        Frame(Report, Vec<u8>, bool),
        Delay(u64),
    }

    #[derive(Default)]
    struct PointerLog(RefCell<Vec<Event>>, std::cell::OnceCell<Instant>);

    impl Output for PointerLog {
        fn now(&self) -> Instant {
            *self.1.get_or_init(Instant::now)
        }
        fn send(&self, report: Report, data: &[u8], release: bool) -> Result<(), SendError> {
            self.0
                .borrow_mut()
                .push(Event::Frame(report, data.to_vec(), release));
            Ok(())
        }
        fn wait_until(&self, deadline: Instant) {
            self.0
                .borrow_mut()
                .push(Event::Delay((deadline - self.now()).as_millis() as u64));
        }
    }

    #[test]
    fn triple_travel_correction_scales_precise_reports_after_rotation() {
        let out = Sink::default();
        let mut s = session();
        s.settings.mode = Mode::Precise;
        s.settings.correct_triple_travel = true;
        let corner = Point { x: 100, y: 200 };
        let middle = Point { x: 50, y: 100 };
        for input in [
            Input::Move { point: corner },
            Input::Down { point: middle },
            Input::Move { point: corner },
            Input::Up,
            Input::Wheel {
                point: corner,
                down: true,
            },
        ] {
            s.handle(input, &out).unwrap();
        }
        let max = 10922;
        let end = (max, max);
        let half = (5461, 5461);
        assert_eq!(
            *out.0.borrow(),
            [
                reports::absolute(end, false, 0),
                reports::absolute(half, false, 0),
                reports::absolute(half, true, 0),
                reports::absolute(end, true, 0),
                reports::absolute(end, false, 0),
                reports::absolute(end, false, 1),
            ]
        );
        s.settings.reverse();
        s.handle(Input::Move { point: corner }, &out).unwrap();
        assert_eq!(
            out.0.borrow().last().unwrap(),
            &reports::absolute((0, max), false, 0)
        );
        s.settings = Settings {
            correct_triple_travel: true,
            ..Settings::for_view(false)
        };
        s.handle(Input::Down { point: corner }, &out).unwrap();
        assert_eq!(
            out.0.borrow().last().unwrap(),
            &reports::touch((10000, 10000), true)
        );
    }

    #[test]
    fn precise_click_aims_presses_and_releases_at_one_absolute_position() {
        use Event::{Delay, Frame};
        let out = PointerLog::default();
        let mut s = session();
        s.settings.mode = Mode::Precise;
        s.handle(
            Input::Down {
                point: Point { x: -1, y: 1 },
            },
            &out,
        )
        .unwrap();
        s.handle(
            Input::Move {
                point: Point { x: 100, y: 0 },
            },
            &out,
        )
        .unwrap();
        s.handle(
            Input::Down {
                point: Point { x: 50, y: 100 },
            },
            &out,
        )
        .unwrap();
        s.handle(Input::Up, &out).unwrap();
        assert_eq!(
            *out.0.borrow(),
            [
                Frame(Report::Absolute, vec![0, 255, 127, 0, 0, 0], false),
                Frame(Report::Absolute, vec![0, 0, 64, 0, 64, 0], false),
                Delay(60),
                Frame(Report::Absolute, vec![1, 0, 64, 0, 64, 0], false),
                Delay(80),
                Frame(Report::Absolute, vec![0, 0, 64, 0, 64, 0], true),
            ]
        );
    }

    #[test]
    fn precise_rotation_covers_all_corners_and_pause_releases_a_drag_immediately() {
        use Event::{Delay, Frame};
        let out = PointerLog::default();
        let mut s = session();
        s.settings.mode = Mode::Precise;
        let point = Point { x: 0, y: 0 };
        for _ in 0..4 {
            s.handle(Input::Move { point }, &out).unwrap();
            s.settings.reverse();
        }
        s.handle(Input::Down { point }, &out).unwrap();
        s.handle(
            Input::Move {
                point: Point { x: 100, y: 200 },
            },
            &out,
        )
        .unwrap();
        s.pause(&out).unwrap();
        s.handle(Input::Up, &out).unwrap();
        assert_eq!(
            *out.0.borrow(),
            [
                Frame(Report::Absolute, vec![0; 6], false),
                Frame(Report::Absolute, vec![0, 255, 127, 0, 0, 0], false),
                Frame(Report::Absolute, vec![0, 255, 127, 255, 127, 0], false),
                Frame(Report::Absolute, vec![0, 0, 0, 255, 127, 0], false),
                Frame(Report::Absolute, vec![0; 6], false),
                Delay(60),
                Frame(Report::Absolute, vec![1, 0, 0, 0, 0, 0], false),
                Frame(Report::Absolute, vec![1, 255, 127, 255, 127, 0], false),
                Frame(Report::Absolute, vec![0, 255, 127, 255, 127, 0], true),
            ]
        );
    }

    struct FailRelease {
        expected: Report,
        frames: Sink,
        remaining: std::cell::Cell<u8>,
    }
    impl Output for FailRelease {
        fn wait(&self, _: u64) {}
        fn send(&self, report: Report, bytes: &[u8], release: bool) -> Result<(), SendError> {
            assert_eq!(report, self.expected);
            self.frames.send(report, bytes, release)?;
            if release && self.remaining.get() > 0 {
                self.remaining.set(self.remaining.get() - 1);
                return Err(SendError::Transport("release failed".into()));
            }
            Ok(())
        }
    }

    #[test]
    fn transient_release_failure_never_replays_a_key_or_home_press() {
        for (report, press) in [
            (Report::Keyboard, &[0x40, 0, 8, 0, 0, 0, 0, 0][..]),
            (Report::Consumer, &[0x40, 0][..]),
        ] {
            let out = FailRelease {
                expected: report,
                frames: Sink::default(),
                remaining: std::cell::Cell::new(1),
            };
            pulse(&out, report, press).unwrap();
            assert_eq!(
                *out.frames.0.borrow(),
                [press, report.idle(), report.idle()]
            );
        }
    }

    #[test]
    fn precise_release_retries_once_at_the_last_position_without_repeating_the_press() {
        for failures in [1, 2] {
            let out = FailRelease {
                expected: Report::Absolute,
                frames: Sink::default(),
                remaining: std::cell::Cell::new(failures),
            };
            let mut s = session();
            s.settings.mode = Mode::Precise;
            s.handle(
                Input::Down {
                    point: Point { x: 50, y: 0 },
                },
                &out,
            )
            .unwrap();
            s.handle(
                Input::Move {
                    point: Point { x: 100, y: 100 },
                },
                &out,
            )
            .unwrap();
            let result = s.handle(Input::Leave, &out);
            if failures == 1 {
                result.unwrap();
            } else {
                assert_eq!(result, Err(SendError::Transport("release failed".into())));
            }
            s.pause(&out).unwrap();
            assert_eq!(
                *out.frames.0.borrow(),
                [
                    [0, 0, 64, 0, 0, 0],
                    [1, 0, 64, 0, 0, 0],
                    [1, 255, 127, 0, 64, 0],
                    [0, 255, 127, 0, 64, 0],
                    [0, 255, 127, 0, 64, 0],
                ]
            );
        }
    }

    #[test]
    fn pointer_quick_click_holds_the_button_and_releases_once() {
        use Event::{Delay, Frame};
        let out = PointerLog::default();
        let mut s = session();
        s.settings.mode = Mode::Pointer;
        s.handle(
            Input::Down {
                point: Point { x: 50, y: 100 },
            },
            &out,
        )
        .unwrap();
        s.handle(Input::Up, &out).unwrap();
        s.handle(Input::Up, &out).unwrap();
        assert_eq!(
            *out.0.borrow(),
            [
                Frame(Report::Mouse, vec![1, 0, 0, 0], false),
                Delay(80),
                Frame(Report::Mouse, vec![0; 4], true),
            ]
        );
    }

    #[test]
    fn focus_change_after_aim_cancels_the_pending_button_press() {
        use crate::safety::Gate;
        #[derive(Default)]
        struct SwitchWindow {
            gate: Gate,
            delivered: Sink,
        }
        impl Output for SwitchWindow {
            fn wait_until(&self, _: Instant) {
                self.gate.pause();
            }
            fn send(&self, report: Report, data: &[u8], release: bool) -> Result<(), SendError> {
                // Focus returned, but the original click belongs to the old focus period.
                if !self.gate.allows(Stamp::default(), true, release) {
                    return Err(SendError::Interrupted);
                }
                self.delivered.send(report, data, release)
            }
        }
        let out = SwitchWindow::default();
        let mut s = session();
        s.settings.mode = Mode::Precise;
        let down = Input::Down {
            point: Point { x: 50, y: 100 },
        };
        assert_eq!(s.handle(down, &out), Err(SendError::Interrupted));
        s.pause(&out).unwrap();
        assert_eq!(*out.delivered.0.borrow(), [vec![0, 0, 64, 0, 64, 0]]);
    }

    #[test]
    fn precise_needs_only_the_absolute_mouse_and_never_clicks_if_positioning_fails() {
        struct Interrupted;
        impl Output for Interrupted {
            fn send(&self, report: Report, _: &[u8], _: bool) -> Result<(), SendError> {
                assert_eq!(report, Report::Absolute);
                Err(SendError::Interrupted)
            }
        }
        let mut s = session();
        s.settings.mode = Mode::Precise;
        assert!(!s.settings.supported([true, true, true, true, false]));
        assert!(s.settings.supported([false, false, false, false, true]));
        assert!(s.settings.supported([true, false, false, false, true]));
        assert_eq!(
            s.handle(
                Input::Down {
                    point: Point { x: 1, y: 1 }
                },
                &Interrupted
            ),
            Err(SendError::Interrupted)
        );
        s.pause(&Interrupted).unwrap();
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
    fn side_buttons_respect_margins_and_begin_from_opposite_edges() {
        for (action, start) in [(SideAction::Back, 0), (SideAction::Forward, 32767)] {
            let out = PointerLog::default();
            let mut s = session();
            s.settings.mode = Mode::Precise;
            s.handle(
                Input::Side {
                    point: Point { x: -1, y: 100 },
                    action: SideAction::Home,
                },
                &out,
            )
            .unwrap();
            assert!(out.0.borrow().is_empty());
            s.handle(
                Input::Side {
                    point: Point { x: 20, y: 90 },
                    action,
                },
                &out,
            )
            .unwrap();
            assert!(s.held.is_none());
            let frames = out.0.borrow();
            let first = frames.iter().find_map(|e| match e {
                Event::Frame(Report::Absolute, b, _) => Some(u16::from_le_bytes([b[1], b[2]])),
                _ => None,
            });
            assert_eq!(first, Some(start));
        }
    }

    #[test]
    fn horizontal_swipes_stay_in_frame_and_release_in_both_absolute_modes() {
        for mode in [Mode::Precise, Mode::Touch] {
            let out = PointerLog::default();
            let mut s = session();
            s.settings.mode = mode;
            let swipe = |x| Input::Swipe {
                point: Point { x, y: 100 },
                right: false,
            };
            s.handle(swipe(-1), &out).unwrap();
            assert!(out.0.borrow().is_empty());
            s.handle(swipe(100), &out).unwrap();
            assert!(s.held.is_none());
            let frames = out.0.borrow();
            let xs: Vec<_> = frames
                .iter()
                .filter_map(|event| match event {
                    Event::Frame(Report::Absolute, b, _) => Some(u16::from_le_bytes([b[1], b[2]])),
                    _ => None,
                })
                .collect();
            if mode == Mode::Precise {
                assert!(xs.len() >= 12);
                assert!(xs.windows(2).all(|p| p[0] >= p[1]));
                assert!(xs.first() > xs.last());
            }
            assert!(frames.iter().any(|e| matches!(e, Event::Frame(_, _, true))));
        }
    }

    #[test]
    fn precise_wheel_compensates_for_ios_direction_and_preserves_rotated_aim() {
        use Event::Frame;
        let out = PointerLog::default();
        let mut s = session();
        s.settings.mode = Mode::Precise;
        let point = Point { x: 0, y: 100 };
        s.handle(Input::Wheel { point, down: true }, &out).unwrap();
        s.settings.reverse();
        s.handle(Input::Wheel { point, down: false }, &out).unwrap();
        s.handle(Input::Move { point }, &out).unwrap();
        s.pause(&out).unwrap();
        assert_eq!(
            *out.0.borrow(),
            [
                Frame(Report::Absolute, vec![0, 0, 0, 0, 64, 1], false),
                Frame(Report::Absolute, vec![0, 0, 64, 0, 0, 255], false),
                Frame(Report::Absolute, vec![0, 0, 64, 0, 0, 0], false),
            ]
        );
    }

    #[test]
    fn precise_wheel_ignores_margins_and_never_releases_an_active_drag() {
        let mut s = session();
        s.settings.mode = Mode::Precise;
        let out = Sink::default();
        let wheel = |x| Input::Wheel {
            point: Point { x, y: 100 },
            down: true,
        };
        s.handle(wheel(101), &out).unwrap();
        assert!(out.0.borrow().is_empty());
        s.handle(
            Input::Down {
                point: Point { x: 50, y: 100 },
            },
            &out,
        )
        .unwrap();
        out.0.borrow_mut().clear();
        s.handle(wheel(80), &out).unwrap();
        s.handle(Input::Up, &out).unwrap();
        assert_eq!(*out.0.borrow(), [[0, 0, 64, 0, 64, 0]]);
    }

    #[test]
    fn pointer_mode_retains_relative_wheel_events() {
        let mut s = session();
        s.settings.mode = Mode::Pointer;
        let out = PointerLog::default();
        s.handle(
            Input::Wheel {
                point: Point { x: 50, y: 100 },
                down: true,
            },
            &out,
        )
        .unwrap();
        assert_eq!(
            *out.0.borrow(),
            [Event::Frame(Report::Mouse, vec![0, 0, 0, 255], false)]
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
    fn input_needs_the_token_and_the_focus_period_of_the_session() {
        let gate = crate::safety::Gate::default();
        let s = session();
        assert!(s.accepts(gate.stamp(), 0));
        assert!(!s.accepts(gate.stamp(), 1));
        gate.blur();
        assert!(!s.accepts(gate.stamp(), 0));
        gate.revoke();
        assert!(!s.accepts(gate.stamp(), 1));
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
        s.settings.mode = Mode::Pointer;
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

    fn wide_pointer_session() -> Session {
        let mut s = session();
        s.settings.mode = Mode::Pointer;
        s.remap(Rect {
            x: 0,
            y: 0,
            width: 3001,
            height: 2001,
        });
        s
    }

    fn move_to(x: i32, y: i32) -> Input {
        Input::Move {
            point: Point { x, y },
        }
    }

    #[test]
    fn fast_pointer_motion_continues_in_further_reports() {
        let mut s = wide_pointer_session();
        let out = Sink::default();
        s.handle(move_to(0, 0), &out).unwrap();
        assert!(out.0.borrow().is_empty());
        s.handle(
            Input::Down {
                point: Point { x: 0, y: 300 },
            },
            &out,
        )
        .unwrap();
        s.handle(move_to(300, 0), &out).unwrap();
        s.handle(Input::Up, &out).unwrap();
        assert_eq!(
            *out.0.borrow(),
            [
                [1, 0, 0, 0],
                [1, 100, 156, 0],
                [1, 100, 156, 0],
                [1, 100, 156, 0],
                [0; 4]
            ]
        );
    }

    #[test]
    fn one_move_sends_a_bounded_burst_and_the_next_one_catches_up() {
        let mut s = wide_pointer_session();
        let out = Sink::default();
        let sent = || {
            let mut frames = out.0.borrow_mut();
            let total: i32 = frames.iter().map(|b| i32::from(b[1] as i8)).sum();
            let count = frames.len();
            frames.clear();
            (count, total)
        };
        s.handle(move_to(0, 0), &out).unwrap();
        s.handle(move_to(1270, 0), &out).unwrap();
        assert_eq!(sent(), (MAX_MOTION, 1016));
        s.handle(move_to(1271, 0), &out).unwrap();
        assert_eq!(sent(), (3, 255));
    }

    fn unfinished_drag() -> Session {
        let mut s = wide_pointer_session();
        let out = Sink::default();
        s.handle(
            Input::Down {
                point: Point { x: 0, y: 0 },
            },
            &out,
        )
        .unwrap();
        s.handle(move_to(1524, 0), &out).unwrap();
        // Eight of twelve reports fit in the ordinary move.
        assert_eq!(&out.0.borrow()[1..], &[[1, 127, 0, 0]; 8]);
        s
    }

    #[test]
    fn release_finishes_a_long_drag_before_hover_resumes() {
        let mut s = unfinished_drag();
        let out = Sink::default();
        s.handle(Input::Up, &out).unwrap();
        s.handle(move_to(1525, 0), &out).unwrap();
        assert_eq!(
            *out.0.borrow(),
            [
                [1, 127, 0, 0],
                [1, 127, 0, 0],
                [1, 127, 0, 0],
                [1, 127, 0, 0],
                [0; 4],
                [0, 1, 0, 0],
            ]
        );
    }

    #[test]
    fn slow_drag_release_discards_excess_motion_after_its_deadline() {
        struct SlowMouse {
            now: std::cell::Cell<Instant>,
            frames: Sink,
        }
        impl Output for SlowMouse {
            fn now(&self) -> Instant {
                self.now.get()
            }
            fn send(&self, report: Report, data: &[u8], release: bool) -> Result<(), SendError> {
                self.now.set(self.now() + Duration::from_millis(150));
                self.frames.send(report, data, release)
            }
        }
        let mut s = unfinished_drag();
        let out = SlowMouse {
            now: std::cell::Cell::new(Instant::now() + Duration::from_secs(1)),
            frames: Sink::default(),
        };
        s.handle(Input::Up, &out).unwrap();
        s.handle(move_to(1525, 0), &out).unwrap();
        assert_eq!(
            *out.frames.0.borrow(),
            [[1, 127, 0, 0], [1, 127, 0, 0], [0; 4], [0, 1, 0, 0],]
        );
    }

    #[test]
    fn leaving_mid_drag_skips_all_remaining_motion() {
        let mut s = unfinished_drag();
        let out = Sink::default();
        s.handle(Input::Leave, &out).unwrap();
        s.handle(Input::Up, &out).unwrap();
        s.handle(move_to(1525, 0), &out).unwrap();
        assert_eq!(*out.0.borrow(), [[0; 4]]);
    }

    #[test]
    fn focus_loss_stops_a_long_motion_and_releases_the_button() {
        #[derive(Default)]
        struct BlurDuringMotion {
            blur_at: usize,
            gate: crate::safety::Gate,
            delivered: Sink,
        }
        impl Output for BlurDuringMotion {
            fn wait(&self, _: u64) {}
            fn send(&self, report: Report, data: &[u8], release: bool) -> Result<(), SendError> {
                if !self.gate.allows(Stamp::default(), true, release) {
                    return Err(SendError::Interrupted);
                }
                self.delivered.send(report, data, release)?;
                if self.delivered.0.borrow().len() == self.blur_at {
                    self.gate.blur();
                }
                Ok(())
            }
        }
        let mut s = wide_pointer_session();
        let out = BlurDuringMotion {
            blur_at: 3,
            ..Default::default()
        };
        s.handle(
            Input::Down {
                point: Point { x: 0, y: 0 },
            },
            &out,
        )
        .unwrap();
        assert_eq!(s.handle(move_to(600, 0), &out), Err(SendError::Interrupted));
        s.pause(&out).unwrap();
        assert_eq!(
            *out.delivered.0.borrow(),
            [[1, 0, 0, 0], [1, 120, 0, 0], [1, 120, 0, 0], [0; 4]]
        );
        // The interrupted motion belongs to the old focus period.
        assert!(s.last.is_none() && !s.busy());

        let mut s = unfinished_drag();
        let out = BlurDuringMotion {
            blur_at: 1,
            ..Default::default()
        };
        assert_eq!(s.handle(Input::Up, &out), Err(SendError::Interrupted));
        assert!(!s.busy());
        s.pause(&out).unwrap();
        assert_eq!(*out.delivered.0.borrow(), [[1, 127, 0, 0], [0; 4]]);
    }

    #[test]
    fn paste_presses_command_before_v_and_releases_it_last() {
        use Event::{Delay, Frame};
        let out = PointerLog::default();
        session().handle(Input::Edit { paste: true }, &out).unwrap();
        let command = vec![8, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(
            *out.0.borrow(),
            [
                Frame(Report::Keyboard, command.clone(), false),
                Delay(30),
                Frame(Report::Keyboard, vec![8, 0, 25, 0, 0, 0, 0, 0], false),
                Delay(40),
                Frame(Report::Keyboard, command, false),
                Delay(25),
                Frame(Report::Keyboard, vec![0; 8], true),
            ]
        );
    }

    #[test]
    fn interrupted_paste_clears_command_without_replaying_v() {
        struct InterruptedPaste {
            frames: Sink,
            fail_at: usize,
        }
        impl Output for InterruptedPaste {
            fn send(&self, report: Report, bytes: &[u8], release: bool) -> Result<(), SendError> {
                assert_eq!(report, Report::Keyboard);
                assert_eq!(release, bytes == report.idle());
                if !release && self.frames.0.borrow().len() == self.fail_at {
                    return Err(SendError::Interrupted);
                }
                self.frames.send(report, bytes, release)
            }
            fn wait(&self, _: u64) {}
        }
        for fail_at in 0..3 {
            let out = InterruptedPaste {
                frames: Sink::default(),
                fail_at,
            };
            assert_eq!(
                session().handle(Input::Edit { paste: true }, &out),
                Err(SendError::Interrupted)
            );
            let frames = out.frames.0.borrow();
            if fail_at == 0 {
                assert!(frames.is_empty());
            } else {
                assert_eq!(frames.len(), fail_at + 1);
                assert_eq!(frames.last().unwrap(), Report::Keyboard.idle());
                assert_eq!(
                    frames.iter().filter(|frame| frame[2] == 25).count(),
                    usize::from(fail_at == 2)
                );
            }
        }
    }

    #[test]
    fn altgr_is_released_before_the_next_physical_key() {
        let out = Sink::default();
        let mut phone = session();
        for json in [
            r#"{"type":"key","code":"Digit2","shift":true,"alt":"right"}"#,
            r#"{"type":"key","code":"KeyY","shift":false}"#,
        ] {
            phone
                .handle(serde_json::from_str(json).unwrap(), &out)
                .unwrap();
        }
        assert_eq!(
            *out.0.borrow(),
            [
                [0x42, 0, 31, 0, 0, 0, 0, 0],
                [0; 8],
                [0, 0, 28, 0, 0, 0, 0, 0],
                [0; 8]
            ]
        );
    }

    #[test]
    fn copy_releases_command() {
        let out = Sink::default();
        session()
            .handle(Input::Edit { paste: false }, &out)
            .unwrap();
        assert_eq!(*out.0.borrow(), [[8, 0, 6, 0, 0, 0, 0, 0], [0; 8]]);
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
                alt: Some(Alt::Left),
            },
            &out,
        );
        assert!(result.is_err());
        assert_eq!(*out.0.borrow(), [false, true, true]);
    }
}
