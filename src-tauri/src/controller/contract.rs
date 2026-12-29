use super::Status;
use crate::{DesktopStatus, window_size::Monitor};
use nearside::{
    agent_session::{self, Frame, Launcher},
    approval::View,
    control::Display,
    geometry::{Orientation, Ratio},
    input::{Mode, Settings},
};
use serde_json::{Value, json};

fn desktop(phone: Status, agent: Option<agent_session::Status>) -> DesktopStatus {
    DesktopStatus {
        updates: false,
        click_through: false,
        phone,
        agent,
    }
}

fn agent(id: u64) -> agent_session::Status {
    agent_session::Status {
        launcher: None,
        remaining: None,
        activity: None,
        id,
        code: None,
        access: None,
        frame: None,
    }
}

fn display() -> Display {
    Display {
        key: "phone".into(),
        view: View::Portrait,
        width: 1100,
        height: 1600,
        revision: 7,
    }
}

fn monitor(ppi: Option<u32>) -> Monitor {
    Monitor {
        id: "DISPLAY1-1920x1080".into(),
        ppi,
    }
}

// Shared with src/bridge.test.ts, which checks them against the TypeScript types.
#[test]
fn statuses_match_the_examples_that_the_webview_reads() {
    let examples: Vec<Value> =
        serde_json::from_str(include_str!("../../../tests/contract/statuses.json")).unwrap();
    let recovering = Status {
        receiver_pin: Some("0042".into()),
        stream: Some(12),
        recovering: true,
        standby: true,
        monitor: Some(monitor(None)),
        error: Some("Receiver stopped.".into()),
        ..Default::default()
    };
    let viewing = Status {
        stream: Some(12),
        attached: true,
        display: Some(display()),
        ..Default::default()
    };
    // Every field, so a new one needs an example.
    let complete = DesktopStatus {
        updates: true,
        click_through: true,
        phone: Status {
            receiver_pin: Some("0042".into()),
            stream: Some(12),
            recovering: true,
            standby: true,
            display: Some(display()),
            monitor: Some(monitor(Some(92))),
            remembered: true,
            profile_count: 2,
            active_settings: Some(Settings {
                mode: Mode::Touch,
                orientation: Orientation::Portrait,
                ratio: Ratio::Full,
                correct_triple_travel: false,
            }),
            saved_settings: Some(Settings {
                mode: Mode::Precise,
                orientation: Orientation::TopRight,
                ratio: Ratio::Wide,
                correct_triple_travel: true,
            }),
            attached: true,
            layout_pending: true,
            bluetooth: true,
            connection: "Connected.".into(),
            sent_mode: Some(Mode::Touch),
            available: [true, false, true, false, true],
            ticket: 2,
            token: Some(3),
            error: Some("Receiver stopped.".into()),
        },
        agent: Some(agent_session::Status {
            launcher: Some(Launcher {
                name: "Test.exe".into(),
                digest: "abc123".into(),
            }),
            remaining: Some(600),
            activity: Some("Typing"),
            id: 6,
            code: Some("123456".into()),
            access: Some("control"),
            frame: Some(Frame {
                id: 19,
                revision: 7,
                width: 1100,
                height: 1600,
            }),
        }),
    };
    let statuses = [
        desktop(Status::default(), None),
        desktop(recovering, Some(agent(4))),
        desktop(
            viewing,
            Some(agent_session::Status {
                remaining: Some(600),
                access: Some("view"),
                ..agent(5)
            }),
        ),
        complete,
    ];
    assert_eq!(json!(statuses), json!(examples));
}
