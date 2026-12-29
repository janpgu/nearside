//! Decisions of the controller and its worker that need no Windows calls.
use crate::{
    control::Request,
    input::{Mode, Session, Settings},
    link::Discovery,
    recovery::Recovery,
    safety::Stamp,
};
use sha2::{Digest, Sha256};
use std::{
    fmt::Write,
    time::{Duration, Instant},
};

/// These end the agent session on arrival, before the worker handles them.
pub fn stops_agent(request: &Request) -> bool {
    matches!(
        request,
        Request::Disable
            | Request::StopReceiver
            | Request::Forget
            | Request::ForgetDevice { .. }
            | Request::Bluetooth { .. }
    )
}

/// These are accepted only while the Nearside window has the foreground.
pub fn needs_foreground(request: &Request) -> bool {
    matches!(
        request,
        Request::Edge { .. }
            | Request::Input { .. }
            | Request::Enable { .. }
            | Request::Reverse { .. }
            | Request::Configure { .. }
    )
}

/// Frequent and internal requests leave the last error visible.
pub fn clears_error(request: &Request) -> bool {
    !matches!(
        request,
        Request::Automation(_)
            | Request::Edge { .. }
            | Request::Input { .. }
            | Request::Layout { .. }
            | Request::Blur
            | Request::Pause
    )
}

/// These can launch the receiver and must not overlap an update.
pub fn starts_receiver(request: &Request) -> bool {
    matches!(request, Request::StartReceiver | Request::Standby(true))
}

/// The state in which the worker considers a request to grant or change control.
pub struct Conditions<'a> {
    /// The stamp is current and the mirror has the foreground.
    pub permitted: bool,
    pub ticket: u64,
    pub discovery: &'a Discovery,
}

impl Conditions<'_> {
    /// The user must have seen this phone and picture, and no session may exist.
    pub fn enable(&self, session: Option<&Session>, ticket: u64, settings: Settings) -> bool {
        session.is_none()
            && self.permitted
            && self.ticket == ticket
            && self.discovery.revision.is_some()
            && settings.supported(self.discovery.available)
    }

    /// The settings that Reverse or Configure would apply to an active session.
    /// `approved` states whether the phone still has a saved approval.
    pub fn change(
        &self,
        session: &Session,
        stamp: Stamp,
        approved: bool,
        request: &Request,
    ) -> Option<Settings> {
        let (Request::Reverse { ticket } | Request::Configure { ticket, .. }) = request else {
            return None;
        };
        if self.ticket != *ticket || session.stamp != stamp || !self.permitted || !approved {
            return None;
        }
        if let Request::Configure {
            token, settings, ..
        } = request
        {
            return (*token == stamp.token && settings.supported(self.discovery.available))
                .then_some(*settings);
        }
        let mut settings = session.settings;
        if settings.mode == Mode::Pointer {
            return None;
        }
        settings.reverse();
        Some(settings)
    }
}

#[derive(Debug, PartialEq)]
pub enum Upkeep {
    Keep,
    /// Lift the current gesture and keep consent.
    Pause,
    /// Lift the current gesture and end the session.
    Stop,
}

/// Compare a session with the current stamp and mirror between requests.
pub fn upkeep(session: Stamp, now: Stamp, mirror_current: bool, focused: bool) -> Upkeep {
    if session.token != now.token || !mirror_current {
        Upkeep::Stop
    } else if session != now || !focused {
        Upkeep::Pause
    } else {
        Upkeep::Keep
    }
}

/// The plan after a receiver ends without a request to stop. Standby waits
/// without a deadline and therefore replaces the limited reconnect window.
pub fn recovery(now: Instant, standby: bool, reconnect: bool, bluetooth: bool) -> Option<Recovery> {
    if standby {
        Some(Recovery::standby(now))
    } else {
        reconnect.then(|| Recovery::new(now, bluetooth))
    }
}

/// How long the worker may sleep. Requests wake it immediately, so only an
/// active session needs frequent foreground checks.
pub fn poll_interval(session: bool, running: bool, since_refresh: Duration) -> Duration {
    if session {
        Duration::from_millis(40)
    } else if running {
        Duration::from_millis(400).saturating_sub(since_refresh)
    } else {
        Duration::from_secs(1)
    }
}

/// Identify a phone's saved display settings without exposing the sender.
pub fn display_key(sender: &[u8; 32]) -> String {
    Sha256::new()
        .chain_update(b"Nearside display settings")
        .chain_update(sender)
        .finalize()
        .iter()
        .fold(String::with_capacity(64), |mut out, b| {
            write!(out, "{b:02x}").unwrap();
            out
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        automation::{Call, Job, Permit},
        edge::Edge,
        geometry::Rect,
        input::Input,
        safety::Gate,
    };

    const SETTINGS: Settings = Settings {
        orientation: crate::geometry::Orientation::Portrait,
        ratio: crate::geometry::Ratio::Full,
        correct_triple_travel: false,
        mode: Mode::Precise,
    };

    fn every_request() -> Vec<(&'static str, Request)> {
        let area = Rect::default();
        let job = Job {
            permit: Permit::new(1, 1, true, Duration::ZERO).into(),
            call: Call::Home {},
            revision: 1,
            done: tokio::sync::oneshot::channel().0,
        };
        vec![
            ("automation", Request::Automation(job)),
            (
                "layout",
                Request::Layout {
                    revision: None,
                    area,
                    viewport: area,
                },
            ),
            ("start", Request::StartReceiver),
            ("standby on", Request::Standby(true)),
            ("standby off", Request::Standby(false)),
            (
                "edge",
                Request::Edge {
                    side: Edge::Left,
                    token: 1,
                    revision: 1,
                },
            ),
            (
                "volume",
                Request::Volume {
                    stream: 1,
                    percent: 1,
                },
            ),
            (
                "picture",
                Request::Picture {
                    stream: 1,
                    inner: false,
                    width: 1,
                    height: 1,
                },
            ),
            ("forget", Request::Forget),
            ("forget device", Request::ForgetDevice { ticket: 1 }),
            ("stop", Request::StopReceiver),
            ("video failed", Request::VideoFailed { stream: 1 }),
            ("bluetooth on", Request::Bluetooth { start: true }),
            ("bluetooth off", Request::Bluetooth { start: false }),
            (
                "enable",
                Request::Enable {
                    ticket: 1,
                    settings: SETTINGS,
                },
            ),
            ("blur", Request::Blur),
            ("pause", Request::Pause),
            ("disable", Request::Disable),
            ("reverse", Request::Reverse { ticket: 1 }),
            ("configure", configure(1, 0, SETTINGS)),
            (
                "input",
                Request::Input {
                    revision: None,
                    token: 1,
                    input: Input::Up,
                },
            ),
        ]
    }

    fn configure(ticket: u64, token: u64, settings: Settings) -> Request {
        Request::Configure {
            ticket,
            token,
            settings,
        }
    }

    fn matching(rule: fn(&Request) -> bool) -> Vec<&'static str> {
        every_request()
            .into_iter()
            .filter(|(_, request)| rule(request))
            .map(|(name, _)| name)
            .collect()
    }

    #[test]
    fn requests_have_the_intended_effect_on_agent_focus_errors_and_updates() {
        assert_eq!(
            matching(stops_agent),
            [
                "forget",
                "forget device",
                "stop",
                "bluetooth on",
                "bluetooth off",
                "disable"
            ]
        );
        assert_eq!(
            matching(needs_foreground),
            ["edge", "enable", "reverse", "configure", "input"]
        );
        assert_eq!(
            matching(|r| !clears_error(r)),
            ["automation", "layout", "edge", "blur", "pause", "input"]
        );
        assert_eq!(matching(starts_receiver), ["start", "standby on"]);
    }

    #[test]
    fn requests_that_stop_the_agent_also_revoke_control() {
        for (name, request) in every_request() {
            let gate = Gate::default();
            request.interrupt(&gate);
            if stops_agent(&request) {
                assert_ne!(gate.stamp().token, 0, "{name}");
            }
        }
    }

    fn paired() -> Discovery {
        Discovery {
            device: Some("phone".into()),
            revision: Some(1),
            available: [true; 5],
            ..Default::default()
        }
    }

    fn session(mode: Mode) -> Session {
        Session::new(
            Stamp::default(),
            Settings { mode, ..SETTINGS },
            Rect::default(),
        )
    }

    #[test]
    fn enabling_needs_every_condition() {
        let discovery = paired();
        let ready = || Conditions {
            permitted: true,
            ticket: 7,
            discovery: &discovery,
        };
        assert!(ready().enable(None, 7, SETTINGS));
        assert!(!ready().enable(None, 6, SETTINGS));
        assert!(!ready().enable(Some(&session(Mode::Touch)), 7, SETTINGS));
        let unfocused = Conditions {
            permitted: false,
            ..ready()
        };
        assert!(!unfocused.enable(None, 7, SETTINGS));
        for discovery in [
            Discovery {
                revision: None,
                ..paired()
            },
            Discovery {
                available: [true, true, true, true, false],
                ..paired()
            },
        ] {
            let unavailable = Conditions {
                discovery: &discovery,
                ..ready()
            };
            assert!(!unavailable.enable(None, 7, SETTINGS));
        }
    }

    #[test]
    fn settings_change_only_for_the_approved_active_session() {
        let discovery = Discovery {
            available: [true, false, true, true, true],
            ..paired()
        };
        let ready = Conditions {
            permitted: true,
            ticket: 7,
            discovery: &discovery,
        };
        let unfocused = Conditions {
            permitted: false,
            ..ready
        };
        let now = Stamp::default();
        let gate = Gate::default();
        gate.blur();
        let precise = session(Mode::Precise);
        let mut reversed = SETTINGS;
        reversed.reverse();
        for (request, expected) in [
            (Request::Reverse { ticket: 7 }, reversed),
            (configure(7, 0, SETTINGS), SETTINGS),
        ] {
            assert_eq!(ready.change(&precise, now, true, &request), Some(expected));
            assert_eq!(ready.change(&precise, now, false, &request), None);
            assert_eq!(ready.change(&precise, gate.stamp(), true, &request), None);
            assert_eq!(unfocused.change(&precise, now, true, &request), None);
        }
        let touch = Settings {
            mode: Mode::Touch,
            ..SETTINGS
        };
        for request in [
            Request::Reverse { ticket: 6 },
            configure(6, 0, SETTINGS),
            configure(7, 1, SETTINGS),
            configure(7, 0, touch),
            Request::Disable,
        ] {
            assert_eq!(ready.change(&precise, now, true, &request), None);
        }
        let reverse = Request::Reverse { ticket: 7 };
        let pointer = session(Mode::Pointer);
        assert_eq!(ready.change(&pointer, now, true, &reverse), None);
    }

    #[test]
    fn focus_changes_pause_but_lost_consent_or_picture_stops() {
        let gate = Gate::default();
        let start = gate.stamp();
        assert_eq!(upkeep(start, start, true, true), Upkeep::Keep);
        assert_eq!(upkeep(start, start, true, false), Upkeep::Pause);
        assert_eq!(upkeep(start, start, false, true), Upkeep::Stop);
        gate.blur();
        assert_eq!(upkeep(start, gate.stamp(), true, true), Upkeep::Pause);
        gate.revoke();
        assert_eq!(upkeep(start, gate.stamp(), true, true), Upkeep::Stop);
    }

    #[test]
    fn standby_takes_precedence_over_a_limited_reconnect() {
        let now = Instant::now();
        assert!(recovery(now, false, false, true).is_none());
        for reconnect in [true, false] {
            let plan = recovery(now, true, reconnect, true).unwrap();
            assert!(plan.is_standby() && !plan.bluetooth);
        }
        for bluetooth in [true, false] {
            let plan = recovery(now, false, true, bluetooth).unwrap();
            assert!(!plan.is_standby());
            assert_eq!(plan.bluetooth, bluetooth);
        }
    }

    #[test]
    fn polling_follows_the_active_work() {
        let ms = Duration::from_millis;
        assert_eq!(poll_interval(true, true, ms(390)), ms(40));
        assert_eq!(poll_interval(false, true, ms(150)), ms(250));
        assert_eq!(poll_interval(false, true, ms(900)), ms(0));
        assert_eq!(poll_interval(false, false, ms(900)), ms(1000));
    }

    #[test]
    fn saved_display_settings_keep_their_key() {
        assert_eq!(
            display_key(&[7; 32]),
            "99d9d0afb4e3b7a644af507087eba18f62bff3ae5de4959c687a105fadf6d9b1"
        );
    }
}
