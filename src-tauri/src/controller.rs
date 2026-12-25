use crate::{
    bluetooth::{Discovery, Peripheral},
    receiver::{self, Mirror},
};
use nearside::{
    geometry::Rect,
    input::{Input, Output, SendError, Session, Settings},
    reports::Report,
    runtime::ReceiverProcess,
    safety::{Gate, Stamp},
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
    UI::WindowsAndMessaging::GetForegroundWindow,
};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Request {
    Layout { area: Rect },
    Attach { area: Rect },
    Detach,
    StartReceiver,
    StopReceiver,
    Bluetooth { start: bool },
    Enable { ticket: u64, settings: Settings },
    Pause,
    Disable,
    Input { token: u64, input: Input },
}

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    bundled: bool,
    receiver_pin: Option<String>,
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
    handle: isize,
    shared: Arc<Shared>,
    sender: SyncSender<(Stamp, Request)>,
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
            handle,
            shared,
            sender,
            stopped: Mutex::new(stopped),
        }
    }

    pub fn pause(&self) {
        self.shared.gate.pause();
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
        match request {
            Request::Pause => self.pause(),
            Request::Input { .. } | Request::Enable { .. } => {}
            _ => self.revoke(),
        }
        let stamp = self.shared.gate.stamp();
        // Reject background events at arrival as well as immediately before transmission.
        if matches!(request, Request::Input { .. } | Request::Enable { .. })
            && unsafe { GetForegroundWindow().0 as isize } != self.handle
        {
            self.pause();
            return Ok(());
        }
        self.sender.try_send((stamp, request)).map_err(|_| {
            self.revoke();
            "Input stopped. The Windows worker is busy or unavailable.".into()
        })
    }
}

#[derive(Default)]
struct Worker {
    receiver: Option<ReceiverProcess>,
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
    stamp: Stamp,
}

impl Output for Sender<'_> {
    fn send(&self, report: Report, bytes: &[u8], release: bool) -> Result<(), SendError> {
        match self.bluetooth.notify(self.revision, report, bytes, || {
            self.gate.allows(self.stamp, self.mirror.focused(), release)
        }) {
            Ok(true) => Ok(()),
            Ok(false) => Err(SendError::Interrupted),
            Err(error) => Err(SendError::Transport(error.to_string())),
        }
    }
}

impl Worker {
    fn pause(&mut self, gate: &Gate, stamp: Stamp) {
        if let (Some(s), Some(mirror), Some(bluetooth), Some(revision)) = (
            &mut self.session,
            &self.mirror,
            &self.bluetooth,
            self.discovery.revision,
        ) {
            let sender = Sender {
                gate,
                mirror,
                bluetooth,
                revision,
                stamp,
            };
            if let Err(SendError::Transport(e)) = s.pause(&sender) {
                self.status.error = Some(e);
                gate.revoke();
                self.session = None;
            } else {
                s.stamp.focus = stamp.focus;
            }
        }
    }

    fn stop(&mut self, gate: &Gate) {
        if self.session.is_some() {
            gate.revoke();
            self.pause(gate, gate.stamp());
            self.session = None;
        }
    }

    fn sync_focus(&mut self, gate: &Gate) {
        let Some(s) = &self.session else { return };
        let stamp = gate.stamp();
        if s.stamp.token != stamp.token || !self.mirror.as_ref().is_some_and(Mirror::current) {
            self.stop(gate);
        } else if stamp.focus != s.stamp.focus || !self.mirror.as_ref().is_some_and(Mirror::focused)
        {
            self.pause(gate, stamp);
        }
    }

    fn refresh(&mut self, gate: &Gate) {
        if let Some(receiver) = &mut self.receiver
            && let Err(error) = receiver.check()
        {
            self.receiver = None;
            self.status.error = Some(error);
        }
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
        stamp: Stamp,
        request: Request,
    ) -> Result<(), String> {
        if !matches!(
            request,
            Request::Input { .. } | Request::Layout { .. } | Request::Pause
        ) {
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
            Request::StartReceiver => {
                if !self.status.bundled || self.mirror.is_some() || self.receiver.is_some() {
                    return Err("Receiver cannot start in this state.".into());
                }
                self.receiver = Some(receiver::start_bundled()?);
            }
            Request::StopReceiver => {
                if self.mirror.is_some() {
                    return Err("Detach the mirror before stopping the receiver.".into());
                }
                self.receiver = None;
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
                    || !gate.allows(stamp, mirror.focused(), false)
                    || self.status.ticket != ticket
                    || self.discovery.revision.is_none()
                    || !self.discovery.available[settings.report() as usize - 1]
                {
                    return Err(
                        "Check the focused mirror and paired phone, then enable again.".into(),
                    );
                }
                self.session = Some(Session::new(stamp, settings, mirror.preview));
            }
            // The message wakes the worker. sync_focus already handled the latest blur.
            Request::Pause => {}
            Request::Disable => self.stop(gate),
            Request::Input { token, input } => {
                if let (Some(s), Some(mirror), Some(bluetooth), Some(revision)) = (
                    &mut self.session,
                    &self.mirror,
                    &self.bluetooth,
                    self.discovery.revision,
                ) && token == stamp.token
                    && stamp == s.stamp
                    && gate.allows(stamp, mirror.focused(), false)
                {
                    let sender = Sender {
                        gate,
                        mirror,
                        bluetooth,
                        revision,
                        stamp,
                    };
                    match s.handle(input, &sender) {
                        Ok(()) => {}
                        Err(SendError::Interrupted) => self.pause(gate, gate.stamp()),
                        Err(SendError::Transport(e)) => return Err(e),
                    }
                }
            }
        }
        Ok(())
    }

    fn run(mut self, window: HWND, shared: Arc<Shared>, receiver: Receiver<(Stamp, Request)>) {
        self.status.bundled = cfg!(feature = "bundled-receiver");
        let gate = &shared.gate;
        let mut last = Instant::now();
        loop {
            let message = receiver.recv_timeout(Duration::from_millis(40));
            if shared.closing.load(Ordering::Acquire) {
                break;
            }
            self.sync_focus(gate);
            match message {
                Ok((stamp, request)) => {
                    if let Err(e) = self.handle(window, gate, stamp, request) {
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
            self.status.receiver_pin = self
                .receiver
                .as_ref()
                .filter(|_| !self.status.attached)
                .map(|r| r.pin.clone());
            self.status.bluetooth = self.bluetooth.is_some();
            self.status.connection.clone_from(&self.discovery.message);
            self.status.available = if self.discovery.revision.is_some() {
                self.discovery.available
            } else {
                [false; 4]
            };
            self.status.token = self.session.as_ref().map(|s| s.stamp.token);
            shared.status.lock().unwrap().clone_from(&self.status);
        }
        self.stop(gate);
        self.receiver = None;
    }
}
