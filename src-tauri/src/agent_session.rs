//! One local client per explicit invitation. A new client never inherits a grant.
use crate::automation::{Call, Permit};
use serde::Serialize;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::oneshot;

static NEXT: AtomicU64 = AtomicU64::new(1);
fn next() -> u64 {
    NEXT.fetch_add(1, Ordering::Relaxed)
}
pub const CLOSED: &str = "MCP session ended. Start MCP again in Mirror tools.";

#[derive(Clone, Copy, Serialize)]
pub struct Frame {
    pub id: u64,
    pub revision: u64,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Serialize)]
pub struct Launcher {
    pub name: String,
    pub digest: String,
}

pub struct Grant {
    pub control: bool,
    pub minutes: u16,
}

#[derive(Serialize)]
pub struct Status {
    pub launcher: Option<Launcher>,
    pub remaining: Option<u64>,
    pub activity: Option<&'static str>,
    pub id: u64,
    pub code: Option<String>,
    pub access: Option<&'static str>,
    pub frame: Option<Frame>,
}

struct Link {
    id: u64,
    stream: u64,
    token: u64,
    code: Option<String>,
    launcher: Option<Launcher>,
    activity: Option<(&'static str, Instant)>,
    deadline: Instant,
    permit: Option<Arc<Permit>>,
    frame: Option<(Frame, oneshot::Sender<Vec<u8>>)>,
}
impl Drop for Link {
    fn drop(&mut self) {
        if let Some(permit) = &self.permit {
            permit.revoke();
        }
    }
}

#[derive(Default)]
pub struct Hub(Mutex<Option<Link>>);

impl Hub {
    pub fn start(&self, stream: u64, token: u64) -> Result<u64, &'static str> {
        let mut slot = self.0.lock().unwrap();
        if slot.is_some() {
            return Err("Stop the current MCP session first.");
        }
        let id = next();
        *slot = Some(Link {
            id,
            stream,
            token,
            code: None,
            launcher: None,
            activity: None,
            deadline: Instant::now() + Duration::from_secs(90),
            permit: None,
            frame: None,
        });
        Ok(id)
    }

    pub fn current(&self, id: u64, stream: Option<u64>, token: u64) -> bool {
        self.0.lock().unwrap().as_ref().is_some_and(|s| {
            s.id == id
                && Some(s.stream) == stream
                && token == s.token
                && s.permit
                    .as_ref()
                    .map_or_else(|| Instant::now() < s.deadline, |p| p.valid(stream, token))
        })
    }

    pub fn stop(&self) {
        self.0.lock().unwrap().take();
    }
    pub fn finish(&self, id: u64) {
        self.0.lock().unwrap().take_if(|s| s.id == id);
    }

    pub fn connected(&self, id: u64, launcher: Option<Launcher>) {
        if let Some(s) = self.0.lock().unwrap().as_mut().filter(|s| s.id == id) {
            s.launcher = launcher;
        }
    }

    pub fn activity(&self, id: u64, call: &Call) {
        let label = match call {
            Call::GetStatus {} => return,
            Call::Screenshot {} => "Viewing",
            Call::Tap { .. } => "Tapping",
            Call::Swipe { .. } => "Swiping",
            Call::Home {} | Call::AppSwitcher {} => "Navigating",
            Call::PressKey { .. } | Call::TypeText { .. } => "Typing",
        };
        if let Some(s) = self
            .0
            .lock()
            .unwrap()
            .as_mut()
            .filter(|s| s.id == id && s.permit.is_some())
        {
            s.activity = Some((label, Instant::now()));
        }
    }

    pub fn status(&self) -> Option<Status> {
        let slot = self.0.lock().unwrap();
        let s = slot.as_ref()?;
        Some(Status {
            id: s.id,
            launcher: s.launcher.clone(),
            remaining: s.permit.as_ref().map(|p| p.remaining()),
            activity: s
                .activity
                .filter(|(_, when)| when.elapsed() < Duration::from_secs(2))
                .map(|(label, _)| label),
            code: s.code.clone(),
            access: s
                .permit
                .as_ref()
                .map(|p| if p.control { "control" } else { "view" }),
            frame: s.frame.as_ref().map(|f| f.0),
        })
    }

    pub fn identify(&self, id: u64) -> Result<String, &'static str> {
        let mut slot = self.0.lock().unwrap();
        let s = slot
            .as_mut()
            .filter(|s| s.id == id && s.permit.is_none() && Instant::now() < s.deadline)
            .ok_or(CLOSED)?;
        if let Some(code) = &s.code {
            return Ok(code.clone());
        }
        let code = format!("{:06}", getrandom::u32().map_err(|_| CLOSED)? % 1_000_000);
        s.code = Some(code.clone());
        Ok(code)
    }

    pub fn approve(
        &self,
        id: u64,
        code: &str,
        grant: Grant,
        stream: Option<u64>,
        token: u64,
        armed: bool,
    ) -> Result<(), &'static str> {
        let mut slot = self.0.lock().unwrap();
        let s = slot
            .as_mut()
            .filter(|s| {
                s.id == id
                    && Some(s.stream) == stream
                    && s.token == token
                    && s.code.as_deref() == Some(code)
                    && Instant::now() < s.deadline
                    && s.permit.is_none()
            })
            .ok_or(CLOSED)?;
        if !matches!(grant.minutes, 10 | 30 | 60 | 120) {
            return Err("Choose an available session length.");
        }
        if grant.control && !armed {
            return Err("Enable phone control first.");
        }
        s.permit = Some(Arc::new(Permit::new(
            s.stream,
            s.token,
            grant.control,
            Duration::from_secs(u64::from(grant.minutes) * 60),
        )));
        s.code = None;
        Ok(())
    }

    pub fn permit(&self, id: u64) -> Option<Arc<Permit>> {
        self.0
            .lock()
            .unwrap()
            .as_ref()
            .filter(|s| s.id == id)?
            .permit
            .clone()
    }

    pub fn capture(
        &self,
        id: u64,
        revision: u64,
        width: i32,
        height: i32,
    ) -> Result<oneshot::Receiver<Vec<u8>>, &'static str> {
        let mut slot = self.0.lock().unwrap();
        let s = slot
            .as_mut()
            .filter(|s| s.id == id && s.permit.is_some())
            .ok_or(CLOSED)?;
        let (tx, rx) = oneshot::channel();
        s.frame = Some((
            Frame {
                id: next(),
                revision,
                width,
                height,
            },
            tx,
        ));
        Ok(rx)
    }

    pub fn deliver(&self, id: u64, bytes: &[u8]) {
        let mut slot = self.0.lock().unwrap();
        if let Some(s) = slot.as_mut()
            && let Some((_, tx)) = s.frame.take_if(|(f, _)| f.id == id)
        {
            let _ = tx.send(bytes.to_vec());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::Job;
    fn grant(control: bool) -> Grant {
        Grant {
            control,
            minutes: 10,
        }
    }

    #[test]
    fn duration_is_bounded_and_activity_never_contains_typed_data() {
        let hub = Hub::default();
        let id = hub.start(1, 2).unwrap();
        let code = hub.identify(id).unwrap();
        for minutes in [0, 11, 121, u16::MAX] {
            assert!(
                hub.approve(
                    id,
                    &code,
                    Grant {
                        control: true,
                        minutes
                    },
                    Some(1),
                    2,
                    true
                )
                .is_err()
            );
        }
        hub.approve(
            id,
            &code,
            Grant {
                control: true,
                minutes: 60,
            },
            Some(1),
            2,
            true,
        )
        .unwrap();
        hub.activity(
            id,
            &Call::TypeText {
                text: "private".into(),
            },
        );
        let status = hub.status().unwrap();
        assert_eq!(status.activity, Some("Typing"));
        assert!((3598..=3600).contains(&status.remaining.unwrap()));
        assert!(!serde_json::to_string(&status).unwrap().contains("private"));
    }

    #[test]
    fn approval_is_scoped_to_the_session_stream_and_control_token() {
        let hub = Hub::default();
        let id = hub.start(1, 2).unwrap();
        assert!(hub.start(1, 2).is_err());
        assert!(hub.permit(id).is_none());
        assert!(hub.capture(id, 1, 1, 1).is_err());
        let code = hub.identify(id).unwrap();
        assert_eq!(code, hub.identify(id).unwrap());
        for (stream, token, armed) in [
            (None, 2, true),
            (Some(9), 2, true),
            (Some(1), 4, true),
            (Some(1), 2, false),
        ] {
            assert!(
                hub.approve(id, &code, grant(true), stream, token, armed)
                    .is_err()
            );
        }
        assert!(
            hub.approve(id, "invalid", grant(true), Some(1), 2, true)
                .is_err()
        );
        hub.approve(id, &code, grant(false), Some(1), 2, false)
            .unwrap();
        assert!(
            hub.approve(id, &code, grant(true), Some(1), 2, true)
                .is_err()
        );
        let (done, _rx) = oneshot::channel();
        let job = Job {
            call: Call::Home {},
            permit: hub.permit(id).unwrap(),
            revision: 2,
            done,
        };
        assert!(!job.active(Some(1), 2));
        assert!(hub.current(id, Some(1), 2));
        assert!(!hub.current(id, Some(1), 3));
        assert!(!hub.current(id, Some(3), 2));
        hub.stop();
        assert!(!job.permit.valid(Some(1), 2));
        let next = hub.start(1, 2).unwrap();
        hub.finish(id);
        assert!(hub.current(next, Some(1), 2));
        assert!(hub.permit(next).is_none());
        assert!(
            hub.approve(id, &code, grant(false), Some(1), 2, true)
                .is_err()
        );
    }

    #[test]
    fn only_approved_agent_input_survives_blur_and_stops_immediately_on_revocation() {
        use crate::{control::Request, safety::Gate};

        let gate = Gate::default();
        let initial = gate.stamp();
        let hub = Hub::default();
        let id = hub.start(1, initial.token).unwrap();
        let code = hub.identify(id).unwrap();
        hub.approve(id, &code, grant(true), Some(1), initial.token, true)
            .unwrap();
        let (done, _rx) = oneshot::channel();
        let job = Job {
            call: Call::Home {},
            permit: hub.permit(id).unwrap(),
            revision: 1,
            done,
        };

        Request::Blur.interrupt(&gate);
        assert!(!gate.allows(initial, true, false));
        assert!(job.allows(initial, gate.stamp(), Some(1)));
        assert!(!job.allows(initial, gate.stamp(), Some(2)));
        assert!(!job.allows(initial, gate.stamp(), None));

        Request::Layout {
            revision: Some(1),
            area: Default::default(),
            viewport: Default::default(),
        }
        .interrupt(&gate);
        assert!(!job.allows(initial, gate.stamp(), Some(1)));
        let resized = gate.stamp();
        assert!(job.allows(resized, gate.stamp(), Some(1)));
        hub.stop();
        assert!(!job.allows(resized, gate.stamp(), Some(1)));
    }

    #[test]
    fn closing_a_client_cancels_waiters_and_stale_frames_never_cross_sessions() {
        let hub = Hub::default();
        let connect = || {
            let id = hub.start(1, 2).unwrap();
            let code = hub.identify(id).unwrap();
            hub.approve(id, &code, grant(true), Some(1), 2, true)
                .unwrap();
            id
        };
        let id = connect();
        let (done, rx) = oneshot::channel();
        let job = Job {
            call: Call::Home {},
            permit: hub.permit(id).unwrap(),
            revision: 1,
            done,
        };
        assert!(job.active(Some(1), 2));
        drop(rx);
        assert!(!job.active(Some(1), 2));
        let mut old = hub.capture(id, 3, 200, 100).unwrap();
        let stale = hub.status().unwrap().frame.unwrap().id;
        hub.finish(id);
        assert_eq!(old.try_recv(), Err(oneshot::error::TryRecvError::Closed));
        assert!(!job.permit.valid(Some(1), 2));
        let mut current = hub.capture(connect(), 4, 100, 200).unwrap();
        hub.deliver(stale, &[1]);
        assert_eq!(current.try_recv(), Err(oneshot::error::TryRecvError::Empty));
        hub.deliver(hub.status().unwrap().frame.unwrap().id, &[2]);
        assert_eq!(current.try_recv().unwrap(), [2]);
    }

    #[test]
    fn late_approval_cannot_resume_expired_pairing() {
        let hub = Hub::default();
        let id = hub.start(1, 2).unwrap();
        let code = hub.identify(id).unwrap();
        hub.0.lock().unwrap().as_mut().unwrap().deadline = Instant::now();
        assert!(!hub.current(id, Some(1), 2));
        assert!(
            hub.approve(id, &code, grant(true), Some(1), 2, true)
                .is_err()
        );
    }
}
