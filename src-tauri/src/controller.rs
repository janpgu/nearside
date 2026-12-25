use crate::{
    bluetooth::{Discovery, Peripheral},
    receiver::Mirror,
};
use nearside::{
    geometry::Rect,
    input::{Input, Output, Session, Settings},
    reports::Report,
    safety::Gate,
};
use serde::{Deserialize, Serialize};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HWND,
    System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Request {
    Layout { area: Rect },
    Attach { area: Rect },
    Detach,
    Bluetooth { start: bool },
    Enable { ticket: u64, settings: Settings },
    Disable,
    Input { token: u64, input: Input },
}

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    attached: bool,
    bluetooth: bool,
    connection: String,
    available: [bool; 4],
    ticket: u64,
    token: Option<u64>,
    error: Option<String>,
}

#[derive(Default)]
struct Shared {
    gate: Gate,
    closing: AtomicBool,
    status: Mutex<Status>,
}

pub struct Controller {
    shared: Arc<Shared>,
    sender: SyncSender<(u64, Request)>,
    stopped: Mutex<Receiver<()>>,
}

impl Controller {
    pub fn start(window: HWND) -> Self {
        let shared = Arc::new(Shared::default());
        let (sender, receiver) = mpsc::sync_channel(12);
        let (finished, stopped) = mpsc::channel();
        let state = shared.clone();
        let handle = window.0 as isize;
        thread::spawn(move || {
            // Keep synchronous WinRT waits off the WebView's STA.
            if let Err(e) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
                state.status.lock().unwrap().error =
                    Some(format!("Windows Runtime unavailable: {e}"));
                return;
            }
            Worker::default().run(HWND(handle as *mut _), state, receiver);
            unsafe { RoUninitialize() };
            let _ = finished.send(());
        });
        Self {
            shared,
            sender,
            stopped: Mutex::new(stopped),
        }
    }

    pub fn revoke(&self) {
        self.shared.gate.revoke();
    }

    pub fn shutdown(&self) {
        self.shared.closing.store(true, Ordering::Release);
        self.revoke();
        // Allow a final lift without waiting indefinitely on an unresponsive driver.
        let _ = self
            .stopped
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_millis(500));
    }

    pub fn status(&self) -> Status {
        self.shared.status.lock().unwrap().clone()
    }

    pub fn dispatch(&self, request: Request) -> Result<(), String> {
        if !matches!(request, Request::Input { .. } | Request::Enable { .. }) {
            self.revoke();
        }
        let epoch = self.shared.gate.epoch();
        self.sender.try_send((epoch, request)).map_err(|_| {
            self.revoke();
            "Input stopped. The Windows worker is busy or unavailable.".into()
        })
    }
}

#[derive(Default)]
struct Worker {
    session: Option<Session>,
    mirror: Option<Mirror>,
    bluetooth: Option<Peripheral>,
    discovery: Discovery,
    status: Status,
}

struct Sender<'a> {
    gate: &'a Gate,
    mirror: &'a Mirror,
    bluetooth: &'a Peripheral,
    revision: u64,
    token: u64,
}

impl Output for Sender<'_> {
    fn send(&self, report: Report, bytes: &[u8], release: bool) -> Result<(), String> {
        self.bluetooth
            .notify(self.revision, report, bytes, || {
                self.gate.allows(self.token, self.mirror.focused(), release)
            })
            .map_err(|e| e.to_string())
    }
}

impl Worker {
    fn stop(&mut self, gate: &Gate) {
        if let Some(mut s) = self.session.take() {
            gate.revoke();
            if let (Some(mirror), Some(bluetooth), Some(revision)) =
                (&self.mirror, &self.bluetooth, self.discovery.revision)
                && let Err(e) = s.lift(&Sender {
                    gate,
                    mirror,
                    bluetooth,
                    revision,
                    token: s.token,
                })
            {
                self.status.error = Some(e);
            }
        }
    }

    fn refresh(&mut self, gate: &Gate) {
        if self.mirror.as_ref().is_some_and(|m| !m.current()) {
            self.stop(gate);
            self.mirror = None;
            self.status.ticket += 1;
            self.status.error =
                Some("Receiver changed. Restore the video and attach again.".into());
        }
        let Some(bluetooth) = &mut self.bluetooth else {
            return;
        };
        match bluetooth.refresh() {
            Ok(next) => {
                if next.revision != self.discovery.revision
                    || next.available != self.discovery.available
                    || next.message != self.discovery.message
                {
                    self.stop(gate);
                    self.status.ticket += 1;
                }
                self.discovery = next;
            }
            Err(e) => {
                self.stop(gate);
                self.bluetooth = None;
                self.discovery = Discovery::default();
                self.status.ticket += 1;
                self.status.error = Some(e.to_string());
            }
        }
    }

    fn handle(
        &mut self,
        window: HWND,
        gate: &Gate,
        epoch: u64,
        request: Request,
    ) -> Result<(), String> {
        if !matches!(request, Request::Input { .. } | Request::Layout { .. }) {
            self.status.error = None;
        }
        match request {
            Request::Layout { area } => {
                if let Some(m) = &mut self.mirror
                    && let Err(e) = m.layout(area)
                {
                    self.mirror = None;
                    return Err(e);
                }
            }
            Request::Attach { area } => {
                self.mirror = Some(Mirror::attach(window, area)?);
                self.status.ticket += 1;
            }
            Request::Detach => {
                self.mirror = None;
                self.status.ticket += 1;
            }
            Request::Bluetooth { start } => {
                self.bluetooth = None;
                self.discovery = Discovery::default();
                self.status.ticket += 1;
                if start {
                    self.bluetooth = Some(Peripheral::start().map_err(|e| e.to_string())?);
                    self.refresh(gate);
                }
            }
            Request::Enable { ticket, settings } => {
                self.refresh(gate);
                let Some(mirror) = &self.mirror else {
                    return Err("Attach the video first.".into());
                };
                if self.session.is_some()
                    || !gate.allows(epoch, mirror.focused(), false)
                    || self.status.ticket != ticket
                    || self.discovery.revision.is_none()
                    || !self.discovery.available[settings.report() as usize - 1]
                {
                    return Err(
                        "Check the focused mirror and paired phone, then enable again.".into(),
                    );
                }
                self.session = Some(Session::new(epoch, settings, mirror.preview));
            }
            Request::Disable => self.stop(gate),
            Request::Input { token, input } => {
                if let (Some(s), Some(mirror), Some(bluetooth), Some(revision)) = (
                    &mut self.session,
                    &self.mirror,
                    &self.bluetooth,
                    self.discovery.revision,
                ) && token == epoch
                    && token == s.token
                    && gate.allows(token, mirror.focused(), false)
                {
                    s.handle(
                        input,
                        &Sender {
                            gate,
                            mirror,
                            bluetooth,
                            revision,
                            token,
                        },
                    )?;
                }
            }
        }
        Ok(())
    }

    fn run(mut self, window: HWND, shared: Arc<Shared>, receiver: Receiver<(u64, Request)>) {
        let gate = &shared.gate;
        let mut last = Instant::now();
        loop {
            let message = receiver.recv_timeout(Duration::from_millis(40));
            if shared.closing.load(Ordering::Acquire) {
                break;
            }
            if self.session.as_ref().is_some_and(|s| {
                !gate.allows(
                    s.token,
                    self.mirror.as_ref().is_some_and(Mirror::focused),
                    false,
                )
            }) {
                self.stop(gate);
            }
            match message {
                Ok((epoch, request)) => {
                    if let Err(e) = self.handle(window, gate, epoch, request) {
                        self.stop(gate);
                        self.status.error = Some(e);
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            if last.elapsed() >= Duration::from_millis(400) {
                self.refresh(gate);
                last = Instant::now();
            }
            self.status.attached = self.mirror.is_some();
            self.status.bluetooth = self.bluetooth.is_some();
            self.status.connection.clone_from(&self.discovery.message);
            self.status.available = if self.discovery.revision.is_some() {
                self.discovery.available
            } else {
                [false; 4]
            };
            self.status.token = self.session.as_ref().map(|s| s.token);
            shared.status.lock().unwrap().clone_from(&self.status);
        }
        self.stop(gate);
    }
}
