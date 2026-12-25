use crate::{
    bluetooth::{Discovery, Peripheral},
    receiver::{self, Mirror},
};
use nearside::{
    approval::{self, Approval, Restore},
    geometry::Rect,
    input::{Input, Output, SendError, Session, Settings},
    reports::Report,
    runtime::ReceiverProcess,
    safety::{Gate, Stamp},
    video::Video,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fmt::Write,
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
    Layout {
        area: Rect,
        viewport: Rect,
    },
    Attach {
        area: Rect,
    },
    Detach,
    StartReceiver,
    Picture {
        stream: u64,
        width: i32,
        height: i32,
    },
    Forget,
    StopReceiver,
    Bluetooth {
        start: bool,
    },
    Enable {
        ticket: u64,
        settings: Settings,
    },
    Pause,
    Disable,
    Input {
        token: u64,
        input: Input,
    },
}

#[derive(Clone, Serialize)]
struct Display {
    key: String,
    width: i32,
    height: i32,
}

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    bundled: bool,
    receiver_pin: Option<String>,
    stream: Option<u64>,
    display: Option<Display>,
    monitor: Option<crate::window_size::Monitor>,
    remembered: bool,
    active_settings: Option<Settings>,
    attached: bool,
    layout_pending: bool,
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
    video: Mutex<Option<(u64, Arc<Video>)>>,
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

    pub fn stream(&self, id: u64) -> Option<Arc<Video>> {
        self.shared
            .video
            .lock()
            .unwrap()
            .as_ref()
            .filter(|(current, _)| *current == id)
            .map(|(_, video)| video.clone())
    }

    pub fn status(&self) -> Status {
        let mut status = self.shared.status.lock().unwrap().clone();
        if status.display.is_some() {
            status.monitor = crate::window_size::monitor(HWND(self.handle as *mut _));
        }
        status
    }

    pub fn dispatch(&self, request: Request) -> Result<(), String> {
        match request {
            Request::Pause => self.pause(),
            Request::Layout { .. } if cfg!(feature = "bundled-receiver") => self.pause(),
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
    approval: Option<Approval>,
    restore: Restore,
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

    fn target(&self) -> Option<[u8; 32]> {
        let sender = self.receiver.as_ref()?.video.sender()?;
        Some(approval::target(sender, self.discovery.device.as_deref()?))
    }

    fn disconnect(&mut self, gate: &Gate) {
        self.stop(gate);
        self.restore.cancel();
        self.mirror = None;
        self.receiver = None;
        self.status.stream = None;
        self.status.display = None;
        self.bluetooth = None;
        self.discovery = Discovery::default();
        self.status.ticket += 1;
    }

    fn restore_control(&mut self, gate: &Gate) {
        if self.session.is_some() {
            return;
        }
        let (Some(mirror), Some(approval), Some(_)) =
            (&self.mirror, &self.approval, self.discovery.revision)
        else {
            return;
        };
        if !approval.matches(self.target()) {
            self.restore.cancel();
            return;
        }
        let settings = approval.settings;
        if mirror.focused()
            && self.discovery.available[settings.report() as usize - 1]
            && self.restore.take_if_ready(Instant::now())
        {
            self.session = Some(Session::new(gate.stamp(), settings, mirror.preview));
        }
    }

    fn refresh(&mut self, gate: &Gate) {
        if let Some(receiver) = &mut self.receiver {
            if receiver.video.ended() {
                self.disconnect(gate);
                return;
            }
            if let Err(error) = receiver.check() {
                self.disconnect(gate);
                self.status.error = Some(error);
                return;
            }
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
                    self.restore.changed(Instant::now());
                    self.stop(gate);
                    self.status.ticket += 1;
                }
                if next.ambiguous
                    || (self.discovery.device.is_some() && self.discovery.device != next.device)
                {
                    self.restore.cancel();
                }
                self.discovery = next;
                self.restore_control(gate);
            }
            Err(e) => {
                self.restore.cancel();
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
            Request::Layout { area, viewport } => {
                self.restore.changed(Instant::now());
                if let Some(m) = &mut self.mirror {
                    if let Err(e) = m.layout(area, viewport) {
                        self.mirror = None;
                        return Err(e);
                    }
                    // dispatch paused the gesture before the mapping changed.
                    if let Some(session) = &mut self.session {
                        session.remap(m.preview);
                    }
                }
            }
            Request::StartReceiver => {
                if !self.status.bundled || self.mirror.is_some() || self.receiver.is_some() {
                    return Err("Receiver cannot start in this state.".into());
                }
                self.receiver = Some(receiver::start_bundled()?);
                self.status.ticket += 1;
                self.status.stream = Some(self.status.ticket);
                if self.approval.is_some() {
                    self.restore = Restore::begin(Instant::now());
                }
                self.bluetooth = Some(Peripheral::start().map_err(|e| e.to_string())?);
            }
            Request::Picture {
                stream,
                width,
                height,
            } => {
                if self.status.stream != Some(stream) {
                    return Ok(());
                }
                let video = self
                    .receiver
                    .as_ref()
                    .ok_or("Receiver stopped.")?
                    .video
                    .clone();
                self.stop(gate);
                self.restore.changed(Instant::now());
                self.mirror = None;
                let sender = video.sender().ok_or("Video source unavailable.")?;
                let key = Sha256::new()
                    .chain_update(b"Nearside display settings")
                    .chain_update(sender)
                    .finalize();
                self.mirror = Some(Mirror::video(window, video, width, height)?);
                self.status.display = Some(Display {
                    key: key.iter().fold(String::with_capacity(64), |mut out, b| {
                        write!(out, "{b:02x}").unwrap();
                        out
                    }),
                    width,
                    height,
                });
                self.status.ticket += 1;
            }
            Request::StopReceiver => self.disconnect(gate),
            Request::Forget => {
                self.restore.cancel();
                self.stop(gate);
                Approval::forget().map_err(|e| format!("Cannot forget phone: {e}"))?;
                self.approval = None;
            }
            Request::Attach { .. } | Request::Detach if self.status.bundled => {
                return Err("External windows are disabled.".into());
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
                self.restore.cancel();
                self.bluetooth = None;
                self.discovery = Discovery::default();
                self.status.ticket += 1;
                if start {
                    self.bluetooth = Some(Peripheral::start().map_err(|e| e.to_string())?);
                    self.refresh(gate);
                }
            }
            Request::Enable { ticket, settings } => {
                self.restore.cancel();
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
                if self.status.bundled {
                    let target = self
                        .target()
                        .ok_or("Check the mirrored phone and Bluetooth pairing.")?;
                    self.approval = Some(
                        Approval::save(target, settings)
                            .map_err(|e| format!("Cannot save control settings: {e}"))?,
                    );
                }
                self.session = Some(Session::new(stamp, settings, mirror.preview));
            }
            // The message wakes the worker. sync_focus already handled the latest blur.
            Request::Pause => {}
            Request::Disable => {
                self.restore.cancel();
                self.stop(gate);
            }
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
        if self.status.bundled {
            self.approval = Approval::load();
        }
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
            self.status.layout_pending =
                self.status.bundled && self.mirror.as_ref().is_some_and(|m| !m.layout_ready());
            self.status.remembered = self.approval.is_some();
            self.status.active_settings = self.session.as_ref().map(|s| s.settings);
            *shared.video.lock().unwrap() = self
                .status
                .stream
                .zip(self.receiver.as_ref().map(|r| r.video.clone()));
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
