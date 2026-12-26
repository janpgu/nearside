use crate::{
    geometry::{Orientation, Point, Ratio, Rect},
    reports::{self, Report, Subscriptions},
    safety::Stamp,
};
use serde::Deserialize;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

// Match IceScreenTouch's single-finger timing without delaying a drag or a safety release.
const MIN_HOLD: Duration = Duration::from_millis(70);
const MIN_GAP: Duration = Duration::from_millis(25);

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

    fn picture(self, preview: Rect) -> Rect {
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

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ShortcutTrigger {
    // Pairings saved in 0.7.0 only knew keyboard automation.
    #[default]
    Keyboard,
    Buttons,
}

impl ShortcutTrigger {
    pub fn report(self, mode: Mode) -> Report {
        match self {
            Self::Keyboard => Report::Keyboard,
            Self::Buttons if mode == Mode::Precise => Report::Absolute,
            Self::Buttons => Report::Mouse,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PasteKey {
    Keyboard,
    Consumer,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Input {
    Down {
        point: Point,
    },
    Move {
        point: Point,
    },
    Up,
    Leave,
    Wheel {
        point: Point,
        down: bool,
    },
    Key {
        code: String,
        shift: bool,
    },
    Home {
        twice: bool,
    },
    Edit {
        paste: bool,
    },
    PasteKey {
        key: PasteKey,
    },
    // Only the native clipboard command can start a configured Shortcut.
    #[serde(skip)]
    Shortcut {
        trigger: ShortcutTrigger,
        receive: bool,
        sent: oneshot::Sender<()>,
    },
}

enum Held {
    Mouse { started: Instant },
    Absolute { at: (u16, u16), started: Instant },
    Touch { at: (u16, u16), started: Instant },
}

pub struct Session {
    pub stamp: Stamp,
    pub settings: Settings,
    picture: Rect,
    last: Option<Point>,
    absolute_position: (u16, u16),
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
            absolute_position: (16384, 16384),
            held: None,
            last_lift: None,
        }
    }

    pub fn change_view(&mut self, approved: Option<Settings>, available: Subscriptions) -> bool {
        // The worker has already lifted the old gesture before a view change.
        self.picture = Rect::default();
        self.absolute_position = (16384, 16384);
        self.last = None;
        let Some(settings) = approved.filter(|s| s.supported(available)) else {
            return false;
        };
        self.settings = settings;
        true
    }

    pub fn remap(&mut self, preview: Rect) {
        self.picture = self.settings.picture(preview);
    }

    pub fn pause(&mut self, out: &impl Output) -> Result<(), SendError> {
        self.last = None;
        self.lift(out)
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
        let precise = self.settings.mode == Mode::Precise;
        let map = |p| {
            if precise {
                self.picture.map_range(p, self.settings.orientation, 32767)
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
                        self.absolute_position = at;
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
                            self.held = Some(Held::Mouse { started: out.now() });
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
                    self.absolute_position = at;
                    if let Some(Held::Absolute { at: last, .. }) = &mut self.held {
                        *last = at;
                    }
                } else if self.settings.mode == Mode::Pointer {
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
                match self.held {
                    Some(Held::Touch { started, .. }) => out.wait_until(started + MIN_HOLD),
                    Some(Held::Mouse { started } | Held::Absolute { started, .. }) => {
                        out.wait_until(started + Duration::from_millis(80))
                    }
                    _ => {}
                }
                self.lift(out)?;
            }
            Input::Key { code, shift } => {
                if let Some(bytes) = reports::key(&code, shift) {
                    pulse(out, Report::Keyboard, &bytes)?;
                }
            }
            Input::Edit { paste: true } if self.held.is_none() => paste(out)?,
            Input::Edit { paste: false } if self.held.is_none() => {
                pulse(out, Report::Keyboard, &[8, 0, 6, 0, 0, 0, 0, 0])?;
            }
            Input::PasteKey { key } if self.held.is_none() => {
                // Both are standard HID Paste usages. Send only the selected one.
                match key {
                    PasteKey::Keyboard => press_and_release(
                        out,
                        Report::Keyboard,
                        &[0, 0, 0x7d, 0, 0, 0, 0, 0],
                        Report::Keyboard.idle(),
                    )?,
                    PasteKey::Consumer => press_and_release(
                        out,
                        Report::Consumer,
                        &0x021du16.to_le_bytes(),
                        Report::Consumer.idle(),
                    )?,
                }
            }
            Input::Shortcut {
                trigger,
                receive,
                sent,
            } if self.held.is_none() && !sent.is_closed() => {
                match trigger {
                    ShortcutTrigger::Buttons => {
                        let mask = if receive { 0b100 } else { 0b010 };
                        if precise {
                            let at = self.absolute_position;
                            aim(out, at)?;
                            if sent.is_closed() {
                                return Ok(());
                            }
                            shortcut_button(
                                out,
                                Report::Absolute,
                                reports::absolute(at, false, 0),
                                mask,
                            )?;
                        } else {
                            shortcut_button(out, Report::Mouse, [0; 4], mask)?;
                        }
                    }
                    ShortcutTrigger::Keyboard => {
                        // Control + Shift + 8 (get) or 9 (put) in Full Keyboard Access.
                        pulse(
                            out,
                            Report::Keyboard,
                            &[3, 0, if receive { 38 } else { 37 }, 0, 0, 0, 0, 0],
                        )?;
                    }
                }
                // Acknowledge only after the transport accepted both edges.
                let _ = sent.send(());
            }
            Input::Home { twice } if self.held.is_none() => {
                pulse(out, Report::Consumer, &[0x40, 0])?;
                if twice {
                    out.wait(70);
                    pulse(out, Report::Consumer, &[0x40, 0])?;
                }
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
                    self.absolute_position = at;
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

fn shortcut_button<const N: usize>(
    out: &impl Output,
    report: Report,
    up: [u8; N],
    mask: u8,
) -> Result<(), SendError> {
    let mut down = up;
    down[0] = mask;
    press_and_release(out, report, &down, &up)
}

fn press_and_release(
    out: &impl Output,
    report: Report,
    down: &[u8],
    up: &[u8],
) -> Result<(), SendError> {
    let press = out.send(report, down, false);
    if press == Err(SendError::Interrupted) {
        return press;
    }
    if press.is_ok() {
        out.wait_until(out.now() + Duration::from_millis(80));
    }
    let release = release_report(out, report, up);
    press.and(release)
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
                mode: Mode::Touch,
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

    #[test]
    fn precise_release_retries_once_at_the_last_position_without_repeating_the_press() {
        struct FailRelease {
            frames: Sink,
            remaining: std::cell::Cell<u8>,
        }
        impl Output for FailRelease {
            fn wait(&self, _: u64) {}
            fn send(&self, report: Report, bytes: &[u8], release: bool) -> Result<(), SendError> {
                assert_eq!(report, Report::Absolute);
                self.frames.send(report, bytes, release)?;
                if release && self.remaining.get() > 0 {
                    self.remaining.set(self.remaining.get() - 1);
                    return Err(SendError::Transport("release failed".into()));
                }
                Ok(())
            }
        }
        for failures in [1, 2] {
            let out = FailRelease {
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

    fn shortcut(trigger: ShortcutTrigger, receive: bool) -> (Input, oneshot::Receiver<()>) {
        let (sent, result) = oneshot::channel();
        (
            Input::Shortcut {
                trigger,
                receive,
                sent,
            },
            result,
        )
    }

    #[test]
    fn precise_shortcuts_use_the_last_absolute_position_even_after_opening_the_panel() {
        use Event::{Delay, Frame};
        for (receive, mask) in [(false, 2), (true, 4)] {
            let out = PointerLog::default();
            let mut s = session();
            s.settings.mode = Mode::Precise;
            s.handle(
                Input::Move {
                    point: Point { x: 100, y: 0 },
                },
                &out,
            )
            .unwrap();
            s.pause(&out).unwrap();
            out.0.borrow_mut().clear();
            let (input, mut sent) = shortcut(ShortcutTrigger::Buttons, receive);
            s.handle(input, &out).unwrap();
            assert_eq!(sent.try_recv(), Ok(()));
            assert_eq!(
                ShortcutTrigger::Buttons.report(s.settings.mode),
                Report::Absolute
            );
            assert_eq!(
                *out.0.borrow(),
                [
                    Frame(Report::Absolute, vec![0, 255, 127, 0, 0, 0], false),
                    Delay(60),
                    Frame(Report::Absolute, vec![mask, 255, 127, 0, 0, 0], false),
                    Delay(80),
                    Frame(Report::Absolute, vec![0, 255, 127, 0, 0, 0], true),
                ]
            );
        }
    }

    #[test]
    fn relative_shortcut_buttons_do_not_move_the_pointer_or_send_keys() {
        use Event::{Delay, Frame};
        for (receive, mask) in [(false, 2), (true, 4)] {
            let out = PointerLog::default();
            let mut s = session();
            s.settings.mode = Mode::Pointer;
            let (input, mut sent) = shortcut(ShortcutTrigger::Buttons, receive);
            s.handle(input, &out).unwrap();
            assert_eq!(sent.try_recv(), Ok(()));
            assert_eq!(
                *out.0.borrow(),
                [
                    Frame(Report::Mouse, vec![mask, 0, 0, 0], false),
                    Delay(80),
                    Frame(Report::Mouse, vec![0; 4], true),
                ]
            );
        }
        assert!(
            serde_json::from_str::<Input>(
                r#"{"type":"shortcut","trigger":"buttons","receive":false}"#
            )
            .is_err()
        );
    }

    #[test]
    fn shortcut_cannot_interrupt_a_drag_or_run_after_cancellation() {
        use oneshot::error::TryRecvError;
        let out = PointerLog::default();
        let mut s = session();
        s.settings.mode = Mode::Pointer;
        s.handle(
            Input::Down {
                point: Point { x: 10, y: 10 },
            },
            &out,
        )
        .unwrap();
        let (input, mut sent) = shortcut(ShortcutTrigger::Buttons, true);
        s.handle(input, &out).unwrap();
        assert_eq!(sent.try_recv(), Err(TryRecvError::Closed));
        s.handle(Input::Up, &out).unwrap();
        let (input, canceled) = shortcut(ShortcutTrigger::Buttons, false);
        drop(canceled);
        s.handle(input, &out).unwrap();
        assert_eq!(
            *out.0.borrow(),
            [
                Event::Frame(Report::Mouse, vec![1, 0, 0, 0], false),
                Event::Delay(80),
                Event::Frame(Report::Mouse, vec![0; 4], true),
            ]
        );
    }

    #[test]
    fn failed_release_never_confirms_a_shortcut_or_repeats_a_press() {
        struct FailRelease(RefCell<Vec<bool>>);
        impl Output for FailRelease {
            fn send(&self, _: Report, _: &[u8], release: bool) -> Result<(), SendError> {
                self.0.borrow_mut().push(release);
                if release {
                    Err(SendError::Transport("disconnected".into()))
                } else {
                    Ok(())
                }
            }
            fn wait(&self, _: u64) {}
        }
        let out = FailRelease(RefCell::default());
        let (input, mut sent) = shortcut(ShortcutTrigger::Buttons, true);
        assert!(session().handle(input, &out).is_err());
        assert_eq!(sent.try_recv(), Err(oneshot::error::TryRecvError::Closed));
        assert_eq!(*out.0.borrow(), [false, true, true]);
    }

    #[test]
    fn dedicated_paste_sends_only_one_selected_usage_and_releases_it() {
        use Event::{Delay, Frame};
        for (key, report, down) in [
            ("keyboard", Report::Keyboard, vec![0, 0, 125, 0, 0, 0, 0, 0]),
            ("consumer", Report::Consumer, vec![29, 2]),
        ] {
            let input =
                serde_json::from_value(serde_json::json!({"type":"pasteKey","key":key})).unwrap();
            let out = PointerLog::default();
            session().handle(input, &out).unwrap();
            assert_eq!(
                *out.0.borrow(),
                [
                    Frame(report, down, false),
                    Delay(80),
                    Frame(report, report.idle().to_vec(), true),
                ]
            );
        }
        assert!(serde_json::from_str::<Input>(r#"{"type":"pasteKey","key":"unknown"}"#).is_err());
    }

    #[test]
    fn dedicated_paste_ignores_held_pointer() {
        let out = PointerLog::default();
        let mut s = session();
        s.settings.mode = Mode::Precise;
        s.handle(
            Input::Down {
                point: Point { x: 10, y: 15 },
            },
            &out,
        )
        .unwrap();
        out.0.borrow_mut().clear();
        for key in [PasteKey::Keyboard, PasteKey::Consumer] {
            s.handle(Input::PasteKey { key }, &out).unwrap();
        }
        assert!(out.0.borrow().is_empty());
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
    fn clipboard_chords_release_all_modifiers() {
        let out = Sink::default();
        session()
            .handle(Input::Edit { paste: false }, &out)
            .unwrap();
        assert_eq!(*out.0.borrow(), [[8, 0, 6, 0, 0, 0, 0, 0], [0; 8]]);
        for (receive, key) in [(false, 37), (true, 38)] {
            let out = Sink::default();
            let (input, mut sent) = shortcut(ShortcutTrigger::Keyboard, receive);
            session().handle(input, &out).unwrap();
            assert_eq!(sent.try_recv(), Ok(()));
            assert_eq!(*out.0.borrow(), [[3, 0, key, 0, 0, 0, 0, 0], [0; 8]]);
        }
        assert!(serde_json::from_str::<Input>(r#"{"type":"shortcut","receive":true}"#).is_err());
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
