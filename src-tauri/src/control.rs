use crate::{
    approval::View,
    geometry::Rect,
    input::{Input, Settings},
    safety::Gate,
};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Request {
    #[serde(skip)]
    Automation(crate::automation::Job),
    Layout {
        revision: Option<u64>,
        area: Rect,
        viewport: Rect,
    },
    StartReceiver,
    #[serde(skip)]
    Standby(bool),
    Edge {
        side: crate::edge::Edge,
        token: u64,
        revision: u64,
    },
    Volume {
        stream: u64,
        percent: u8,
    },
    Picture {
        stream: u64,
        inner: bool,
        width: i32,
        height: i32,
    },
    Forget,
    ForgetDevice {
        ticket: u64,
    },
    StopReceiver,
    VideoFailed {
        stream: u64,
    },
    Bluetooth {
        start: bool,
    },
    Enable {
        ticket: u64,
        settings: Settings,
    },
    Blur,
    Pause,
    Disable,
    Reverse {
        ticket: u64,
    },
    Configure {
        ticket: u64,
        token: u64,
        settings: Settings,
    },
    Input {
        revision: Option<u64>,
        token: u64,
        input: Input,
    },
}

#[derive(Clone, Serialize)]
pub struct Display {
    pub key: String,
    #[serde(skip)]
    pub view: View,
    pub width: i32,
    pub height: i32,
    pub revision: u64,
}

impl Request {
    // Invalidate queued gestures immediately, before the Windows worker can
    // finish a previous drag. A picture change never grants or clears consent.
    pub fn interrupt(&self, gate: &Gate) {
        match self {
            Self::Blur => gate.blur(),
            Self::Pause
            | Self::Layout { .. }
            | Self::Picture { .. }
            | Self::Reverse { .. }
            | Self::Configure { .. } => gate.pause(),
            Self::VideoFailed { .. }
            | Self::Standby(_)
            | Self::Automation(_)
            | Self::Input { .. }
            | Self::Edge { .. }
            | Self::Enable { .. }
            | Self::Volume { .. } => {}
            Self::StartReceiver
            | Self::StopReceiver
            | Self::Forget
            | Self::ForgetDevice { .. }
            | Self::Bluetooth { .. }
            | Self::Disable => gate.revoke(),
        }
    }

    pub fn current_for(&self, display: Option<&Display>, active: Option<u64>) -> bool {
        match self {
            Self::Volume { stream, .. }
            | Self::Picture { stream, .. }
            | Self::VideoFailed { stream } => Some(*stream) == active,
            Self::Edge { revision, .. } => Some(*revision) == display.map(|d| d.revision),
            Self::Input { revision, .. } | Self::Layout { revision, .. } => {
                *revision == display.map(|d| d.revision)
            }
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        approval::Approval,
        geometry::Point,
        input::{Output, SendError, Session},
        reports::{self, Report},
    };
    use std::cell::RefCell;

    #[test]
    fn only_the_managed_receiver_can_start_a_mirror() {
        for request in [
            r#"{"type":"attach","area":{"x":0,"y":0,"width":200,"height":200}}"#,
            r#"{"type":"detach"}"#,
        ] {
            assert!(serde_json::from_str::<Request>(request).is_err());
        }
        assert!(matches!(
            serde_json::from_str::<Request>(r#"{"type":"startReceiver"}"#),
            Ok(Request::StartReceiver)
        ));
    }

    #[test]
    fn late_video_callbacks_cannot_interrupt_a_replacement_receiver() {
        for event in [
            Request::VideoFailed { stream: 1 },
            Request::Picture {
                stream: 1,
                inner: false,
                width: 320,
                height: 480,
            },
            Request::Volume {
                stream: 1,
                percent: 50,
            },
        ] {
            assert!(event.current_for(None, Some(1)));
            assert!(!event.current_for(None, Some(2)));
            assert!(!event.current_for(None, None));
        }
    }

    #[derive(Default)]
    struct Touches(RefCell<Vec<Vec<u8>>>);
    impl Output for Touches {
        fn send(&self, report: Report, bytes: &[u8], _: bool) -> Result<(), SendError> {
            assert_eq!(report, Report::Touch);
            self.0.borrow_mut().push(bytes.to_vec());
            Ok(())
        }
        fn wait(&self, _: u64) {}
    }

    #[test]
    fn applying_settings_interrupts_queued_input_without_granting_control() {
        let gate = Gate::default();
        let before = gate.stamp();
        Request::Configure {
            ticket: 1,
            token: before.token,
            settings: Settings::for_view(false),
        }
        .interrupt(&gate);
        assert!(!gate.allows(before, true, false));
        assert_eq!(gate.stamp().token, before.token);
        assert!(!gate.allows(gate.stamp(), false, false));
    }

    #[test]
    fn folds_lift_contacts_preserve_consent_and_wait_for_current_bounds() {
        let gate = Gate::default();
        let start = gate.stamp();
        let settings = Settings::for_view(false);
        let approval = Approval::updated(None, [1; 32], View::Portrait, settings);
        let mut session = Session::new(
            start,
            settings,
            Rect {
                x: 0,
                y: 0,
                width: 101,
                height: 201,
            },
        );
        let out = Touches::default();
        let tap = |x, y| Input::Down {
            point: Point { x, y },
        };
        session.handle(tap(50, 100), &out).unwrap();
        for (index, (inner, width, height)) in [
            (true, 201, 101),
            (true, 101, 201),
            (false, 101, 201),
            (true, 201, 101),
        ]
        .into_iter()
        .enumerate()
        {
            let previous = gate.stamp();
            Request::Picture {
                stream: 1,
                inner,
                width,
                height,
            }
            .interrupt(&gate);
            assert!(!gate.allows(previous, true, false));
            assert_eq!(gate.stamp().token, start.token);
            session.pause(&out).unwrap();
            assert!(
                out.0
                    .borrow()
                    .ends_with(&[reports::touch((5000, 5000), false).to_vec(), vec![0; 13]])
            );
            let display = Display {
                key: "same".into(),
                view: View::new(inner, width > height),
                width,
                height,
                revision: index as u64 + 1,
            };
            assert!(session.change_view(Some(approval.settings(display.view)), [true; 5]));
            assert_eq!(session.handle(tap(0, 0), &out), Err(SendError::Interrupted));
            let area = Rect {
                x: 10,
                y: 20,
                width,
                height,
            };
            let layout = |revision| Request::Layout {
                revision,
                area,
                viewport: area,
            };
            let stale = Some(display.revision - 1);
            assert!(!layout(stale).current_for(Some(&display), Some(1)));
            assert!(
                !Request::Input {
                    revision: stale,
                    token: start.token,
                    input: tap(50, 50)
                }
                .current_for(Some(&display), Some(1))
            );
            let current = layout(Some(display.revision));
            assert!(current.current_for(Some(&display), Some(1)));
            current.interrupt(&gate);
            session.remap(area);
            session.handle(tap(10, 20), &out).unwrap();
            let corner = if width > height { (0, 10000) } else { (0, 0) };
            assert_eq!(
                out.0.borrow().last().unwrap(),
                &reports::touch(corner, true)
            );
            session.handle(Input::Up, &out).unwrap();
            session
                .handle(tap(10 + width / 2, 20 + height / 2), &out)
                .unwrap();
        }
        Request::Disable.interrupt(&gate);
        Request::Picture {
            stream: 1,
            inner: false,
            width: 101,
            height: 201,
        }
        .interrupt(&gate);
        assert_ne!(gate.stamp().token, start.token);
    }

    #[test]
    fn a_changed_target_or_missing_report_cannot_resume_input() {
        let settings = Settings::for_view(false);
        let mut session = Session::new(Gate::default().stamp(), settings, Rect::default());
        assert!(!session.change_view(None, [true; 5]));
        assert!(!session.change_view(Some(settings), [true, false, true, true, true]));
        assert_eq!(
            session.handle(Input::Home { twice: false }, &Touches::default()),
            Err(SendError::Interrupted)
        );
    }
}
