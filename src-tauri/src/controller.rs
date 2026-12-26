use crate::{
    bluetooth::{Discovery, Peripheral},
    receiver::{self, Mirror},
};
use nearside::{
    approval::{self, Approval, Restore, View},
    control::{Display, Request},
    input::{Mode, Output, SendError, Session, Settings, ShortcutTrigger},
    reports::{Report, Subscriptions},
    runtime::ReceiverProcess,
    safety::{Gate, Stamp},
    video::Video,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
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

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    #[serde(skip)]
    clipboard_target: Option<[u8; 32]>,
    bundled: bool,
    receiver_pin: Option<String>,
    stream: Option<u64>,
    display: Option<Display>,
    monitor: Option<crate::window_size::Monitor>,
    remembered: bool,
    active_settings: Option<Settings>,
    saved_settings: Option<Settings>,
    attached: bool,
    layout_pending: bool,
    bluetooth: bool,
    connection: String,
    sent_mode: Option<Mode>,
    available: Subscriptions,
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

#[derive(Clone)]
pub struct ClipboardAccess {
    shared: Arc<Shared>,
    handle: isize,
    pub target: [u8; 32],
    stamp: Stamp,
}

impl ClipboardAccess {
    pub fn current(&self) -> bool {
        let status = self.shared.status.lock().unwrap();
        status.bundled
            && status.attached
            && !status.layout_pending
            && status.token == Some(self.stamp.token)
            && status.clipboard_target == Some(self.target)
            && self.shared.gate.allows(
                self.stamp,
                unsafe { GetForegroundWindow().0 as isize } == self.handle,
                false,
            )
            && self
                .shared
                .video
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|(_, v)| !v.ended())
    }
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

    pub fn clipboard_access(&self, token: u64) -> Result<ClipboardAccess, &'static str> {
        let stamp = self.shared.gate.stamp();
        let status = self.shared.status.lock().unwrap();
        let target = status
            .clipboard_target
            .ok_or("Enable control for the paired iPhone first.")?;
        let access = ClipboardAccess {
            shared: self.shared.clone(),
            handle: self.handle,
            target,
            stamp,
        };
        drop(status);
        if token != stamp.token || !access.current() {
            return Err("Focus the active iPhone mirror first.");
        }
        Ok(access)
    }

    pub async fn trigger_shortcut(
        &self,
        token: u64,
        trigger: ShortcutTrigger,
        receive: bool,
    ) -> Result<(), &'static str> {
        let status = self.status();
        let mode = status.active_settings.ok_or("Enable control first.")?.mode;
        if status.token != Some(token) || !status.available[trigger.report(mode) as usize - 1] {
            return Err("Shortcut trigger unavailable. Switch to manual mode and retry.");
        }
        let (sent, result) = tokio::sync::oneshot::channel();
        self.dispatch(Request::Input {
            revision: status.display.map(|display| display.revision),
            token,
            input: nearside::input::Input::Shortcut {
                trigger,
                receive,
                sent,
            },
        })
        .map_err(|_| "Cannot trigger the iPhone Shortcut.")?;
        tokio::time::timeout(Duration::from_secs(3), result)
            .await
            .map_err(|_| "Bluetooth did not confirm the trigger in time.")?
            .map_err(|_| "Trigger interrupted. Check focus and Bluetooth, then retry.")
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
        request.interrupt(&self.shared.gate, cfg!(feature = "bundled-receiver"));
        let stamp = self.shared.gate.stamp();
        // Reject background events at arrival as well as immediately before transmission.
        if matches!(
            request,
            Request::Input { .. }
                | Request::Enable { .. }
                | Request::Reverse { .. }
                | Request::Configure { .. }
        ) && unsafe { GetForegroundWindow().0 as isize } != self.handle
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
    last_gesture: Cell<Option<(Mode, Instant)>>,
}

struct Sender<'a> {
    gate: &'a Gate,
    mode: Mode,
    last_gesture: &'a Cell<Option<(Mode, Instant)>>,
    mirror: &'a Mirror,
    bluetooth: &'a Peripheral,
    revision: u64,
    stamp: Stamp,
}

impl Output for Sender<'_> {
    fn wait_until(&self, deadline: Instant) {
        while self.gate.stamp() == self.stamp {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            thread::sleep(remaining.min(Duration::from_millis(5)));
        }
    }

    fn send(&self, report: Report, bytes: &[u8], release: bool) -> Result<(), SendError> {
        match self.bluetooth.notify(self.revision, report, bytes, || {
            self.gate.allows(self.stamp, self.mirror.focused(), release)
        }) {
            Ok(true) => {
                if release
                    && (matches!(report, Report::Mouse | Report::Absolute)
                        || (report == Report::Touch && bytes == Report::Touch.idle()))
                {
                    self.last_gesture.set(Some((self.mode, Instant::now())));
                }
                Ok(())
            }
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
                mode: s.settings.mode,
                last_gesture: &self.last_gesture,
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

    fn saved_settings(&self) -> Option<Settings> {
        let display = self.status.display.as_ref()?;
        let approval = self.approval.as_ref()?;
        approval
            .matches(self.target())
            .then(|| approval.settings(display.view))
    }

    fn remember(&mut self, settings: Settings) -> Result<(), String> {
        let target = self
            .target()
            .ok_or("Check the mirrored phone and Bluetooth pairing.")?;
        let display = self.status.display.as_ref().ok_or("No live picture.")?;
        let approval = Approval::updated(self.approval.as_ref(), target, display.view, settings);
        approval
            .save()
            .map_err(|e| format!("Cannot save control settings: {e}"))?;
        self.approval = Some(approval);
        Ok(())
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
        let (Some(mirror), Some(_)) = (&self.mirror, self.discovery.revision) else {
            return;
        };
        let Some(settings) = self.saved_settings() else {
            self.restore.cancel();
            return;
        };
        if mirror.focused()
            && settings.supported(self.discovery.available)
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
                    || next.device != self.discovery.device
                    || next.ambiguous != self.discovery.ambiguous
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
        if !request.current_for(self.status.display.as_ref()) {
            return Ok(());
        }
        if !matches!(
            request,
            Request::Input { .. } | Request::Layout { .. } | Request::Pause
        ) {
            self.status.error = None;
        }
        match request {
            Request::Layout { area, viewport, .. } => {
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
                inner,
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
                self.restore.changed(Instant::now());
                let sender = video.sender().ok_or("Video source unavailable.")?;
                let key = Sha256::new()
                    .chain_update(b"Nearside display settings")
                    .chain_update(sender)
                    .finalize();
                self.mirror = Some(Mirror::video(window, video, width, height)?);
                self.status.ticket += 1;
                self.status.display = Some(Display {
                    revision: self.status.ticket,
                    view: View::new(inner, width > height),
                    key: key.iter().fold(String::with_capacity(64), |mut out, b| {
                        write!(out, "{b:02x}").unwrap();
                        out
                    }),
                    width,
                    height,
                });
                self.refresh(gate);
                let settings = self.saved_settings();
                if let Some(session) = &mut self.session
                    && !session.change_view(settings, self.discovery.available)
                {
                    self.stop(gate);
                }
            }
            Request::StopReceiver => self.disconnect(gate),
            Request::Forget => {
                self.restore.cancel();
                self.stop(gate);
                crate::windows_clipboard::forget()?;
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
                    || !settings.supported(self.discovery.available)
                {
                    return Err(
                        "Check the focused mirror and paired phone, then enable again.".into(),
                    );
                }
                let preview = mirror.preview;
                if self.status.bundled {
                    self.remember(settings)?;
                }
                self.session = Some(Session::new(stamp, settings, preview));
            }
            Request::Reverse { ticket } | Request::Configure { ticket, .. } => {
                self.refresh(gate);
                let (Some(session), Some(mirror)) = (&self.session, &self.mirror) else {
                    return Ok(());
                };
                if self.status.ticket != ticket
                    || session.stamp != stamp
                    || !gate.allows(stamp, mirror.focused(), false)
                    || (self.status.bundled && self.saved_settings().is_none())
                {
                    return Ok(());
                }
                let settings = if let Request::Configure {
                    token, settings, ..
                } = request
                {
                    if token != stamp.token || !settings.supported(self.discovery.available) {
                        return Ok(());
                    }
                    settings
                } else {
                    let mut settings = session.settings;
                    if settings.mode == Mode::Pointer {
                        return Ok(());
                    }
                    settings.reverse();
                    settings
                };
                let preview = mirror.preview;
                if self.status.bundled {
                    self.remember(settings)?;
                }
                if let Some(session) = &mut self.session {
                    session.settings = settings;
                    session.remap(preview);
                }
            }
            // The message wakes the worker. sync_focus already handled the latest blur.
            Request::Pause => {}
            Request::Disable => {
                self.restore.cancel();
                self.stop(gate);
            }
            Request::Input { token, input, .. } => {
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
                        mode: s.settings.mode,
                        last_gesture: &self.last_gesture,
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
            self.status.saved_settings = self.saved_settings();
            self.status.clipboard_target = self.status.saved_settings.and_then(|_| self.target());
            if self.session.is_none() || self.status.layout_pending {
                self.last_gesture.set(None);
            }
            self.status.sent_mode = self
                .last_gesture
                .get()
                .filter(|(_, t)| t.elapsed() < Duration::from_secs(1))
                .map(|(mode, _)| mode);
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
                [false; Report::ALL.len()]
            };
            self.status.token = self.session.as_ref().map(|s| s.stamp.token);
            shared.status.lock().unwrap().clone_from(&self.status);
        }
        self.stop(gate);
        self.receiver = None;
    }
}
