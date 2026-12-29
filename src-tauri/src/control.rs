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
        edge::Edge,
        geometry::{Orientation, Point, Ratio},
        input::{Mode, Output, SendError, Session, SideAction},
        reports::{self, Alt, Report},
    };
    use serde::de::DeserializeOwned;
    use serde_json::{Value, json};
    use std::{cell::RefCell, collections::BTreeSet};

    // Name every field without `..`, so adding or renaming a variant or a field
    // does not compile until this and the shared examples are updated.
    fn encode(request: Request) -> Value {
        without_nulls(match request {
            Request::Automation(_) | Request::Standby(_) => {
                unreachable!("the WebView cannot send this")
            }
            Request::StartReceiver => json!({"type":"startReceiver"}),
            Request::StopReceiver => json!({"type":"stopReceiver"}),
            Request::Forget => json!({"type":"forget"}),
            Request::Blur => json!({"type":"blur"}),
            Request::Pause => json!({"type":"pause"}),
            Request::Disable => json!({"type":"disable"}),
            Request::ForgetDevice { ticket } => json!({"type":"forgetDevice","ticket":ticket}),
            Request::Reverse { ticket } => json!({"type":"reverse","ticket":ticket}),
            Request::Bluetooth { start } => json!({"type":"bluetooth","start":start}),
            Request::VideoFailed { stream } => json!({"type":"videoFailed","stream":stream}),
            Request::Volume { stream, percent } => {
                json!({"type":"volume","stream":stream,"percent":percent})
            }
            Request::Picture {
                stream,
                inner,
                width,
                height,
            } => {
                json!({"type":"picture","stream":stream,"inner":inner,"width":width,"height":height})
            }
            Request::Layout {
                revision,
                area,
                viewport,
            } => json!({"type":"layout","revision":revision,"area":area,"viewport":viewport}),
            Request::Edge {
                side,
                token,
                revision,
            } => {
                let side = match side {
                    Edge::Left => "left",
                    Edge::Right => "right",
                };
                json!({"type":"edge","side":side,"token":token,"revision":revision})
            }
            Request::Enable { ticket, settings } => {
                json!({"type":"enable","ticket":ticket,"settings":settings})
            }
            Request::Configure {
                ticket,
                token,
                settings,
            } => json!({"type":"configure","ticket":ticket,"token":token,"settings":settings}),
            Request::Input {
                revision,
                token,
                input,
            } => {
                json!({"type":"input","revision":revision,"token":token,"input":encode_input(input)})
            }
        })
    }

    fn encode_input(input: Input) -> Value {
        let at = |Point { x, y }| json!({"x":x,"y":y});
        without_nulls(match input {
            Input::Side { point, action } => {
                let action = match action {
                    SideAction::Home => "home",
                    SideAction::Switcher => "switcher",
                    SideAction::Back => "back",
                    SideAction::Forward => "forward",
                };
                json!({"type":"side","point":at(point),"action":action})
            }
            Input::Down { point } => json!({"type":"down","point":at(point)}),
            Input::Move { point } => json!({"type":"move","point":at(point)}),
            Input::Up => json!({"type":"up"}),
            Input::Leave => json!({"type":"leave"}),
            Input::Swipe { point, right } => {
                json!({"type":"swipe","point":at(point),"right":right})
            }
            Input::Wheel { point, down } => {
                json!({"type":"wheel","point":at(point),"down":down})
            }
            Input::Key { code, shift, alt } => {
                let alt = alt.map(|alt| match alt {
                    Alt::Left => "left",
                    Alt::Right => "right",
                });
                json!({"type":"key","code":code,"shift":shift,"alt":alt})
            }
            Input::Home { twice } => json!({"type":"home","twice":twice}),
            Input::PasteWindows { layout, .. } => json!({"type":"pasteWindows","layout":layout}),
            Input::Edit { paste } => json!({"type":"edit","paste":paste}),
        })
    }

    // The WebView omits absent optional fields.
    fn without_nulls(mut value: Value) -> Value {
        value.as_object_mut().unwrap().retain(|_, v| !v.is_null());
        value
    }

    // Serde lists every accepted name when it rejects an unknown one:
    // unknown variant `?`, expected one of `left`, `right`
    fn names<T: DeserializeOwned>(unknown: Value) -> BTreeSet<String> {
        let error = serde_json::from_value::<T>(unknown).err().unwrap();
        let error = error.to_string();
        assert!(error.starts_with("unknown variant `?`"), "{error}");
        error
            .split('`')
            .skip(3)
            .step_by(2)
            .map(Into::into)
            .collect()
    }

    // Shared with src/bridge.test.ts, which checks them against the TypeScript types.
    #[test]
    fn every_webview_request_has_an_example_that_parses_completely() {
        let examples: Vec<Value> =
            serde_json::from_str(include_str!("../../tests/contract/requests.json")).unwrap();
        for example in &examples {
            let request = serde_json::from_value(example.clone())
                .unwrap_or_else(|error| panic!("{example}: {error}"));
            assert_eq!(encode(request), *example);
        }
        let used = |path: &str| -> BTreeSet<String> {
            let values = examples.iter().filter_map(|e| e.pointer(path));
            values.map(|v| v.as_str().unwrap().into()).collect()
        };
        assert_eq!(used("/type"), names::<Request>(json!({"type":"?"})));
        assert_eq!(used("/input/type"), names::<Input>(json!({"type":"?"})));
        assert_eq!(used("/input/action"), names::<SideAction>(json!("?")));
        assert_eq!(used("/input/alt"), names::<Alt>(json!("?")));
        assert_eq!(used("/side"), names::<Edge>(json!("?")));
        assert_eq!(used("/settings/mode"), names::<Mode>(json!("?")));
        assert_eq!(
            used("/settings/orientation"),
            names::<Orientation>(json!("?"))
        );
        assert_eq!(used("/settings/ratio"), names::<Ratio>(json!("?")));
    }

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
