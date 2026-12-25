use crate::{
    geometry::{Orientation, Point, Ratio, Rect},
    reports::{self, Report},
};
use serde::Deserialize;
use std::time::Duration;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub orientation: Orientation,
    pub ratio: Ratio,
    pub pointer: bool,
}

impl Settings {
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

pub struct Session {
    pub token: u64,
    pub settings: Settings,
    picture: Rect,
    last: Option<Point>,
    held: Option<Vec<u8>>,
}

pub trait Output {
    fn send(&self, report: Report, bytes: &[u8], release: bool) -> Result<(), String>;
    fn wait(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

impl Session {
    pub fn new(token: u64, settings: Settings, preview: Rect) -> Self {
        Self {
            token,
            settings,
            picture: preview.picture(settings.ratio, settings.orientation),
            last: None,
            held: None,
        }
    }

    pub fn lift(&mut self, out: &impl Output) -> Result<(), String> {
        if let Some(bytes) = self.held.take() {
            out.send(self.settings.report(), &bytes, true)?;
        }
        Ok(())
    }

    fn contact(&mut self, out: &impl Output, at: (u16, u16)) -> Result<(), String> {
        self.held = Some(reports::touch(at, false).to_vec());
        out.send(Report::Touch, &reports::touch(at, true), false)
    }

    pub fn handle(&mut self, input: Input, out: &impl Output) -> Result<(), String> {
        let map = |p| self.picture.map(p, self.settings.orientation);
        match input {
            Input::Down { point } if self.held.is_none() => {
                let Some(at) = map(point) else { return Ok(()) };
                self.last = Some(point);
                if self.settings.pointer {
                    self.held = Some(Report::Mouse.idle().to_vec());
                    out.send(Report::Mouse, &reports::mouse(0, 0, 0, true), false)?;
                } else {
                    self.contact(out, at)?;
                    out.wait(25);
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
            Input::Leave => {
                self.last = None;
                self.lift(out)?;
            }
            Input::Up => self.lift(out)?,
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

fn pulse(out: &impl Output, report: Report, bytes: &[u8]) -> Result<(), String> {
    let press = out.send(report, bytes, false);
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
        fn send(&self, _: Report, data: &[u8], _: bool) -> Result<(), String> {
            self.0.borrow_mut().push(data.to_vec());
            Ok(())
        }
        fn wait(&self, _: u64) {}
    }
    fn session() -> Session {
        Session::new(
            1,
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
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[2], reports::touch((5000, 5000), false));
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
        assert_eq!(frames.len(), 10);
        assert_eq!(frames[0], reports::touch((5000, 2000), true));
        assert_eq!(frames[9], reports::touch((5000, 0), false));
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
            fn send(&self, _: Report, _: &[u8], release: bool) -> Result<(), String> {
                self.0.borrow_mut().push(release);
                Err("disconnected".into())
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
