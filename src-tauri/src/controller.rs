use crate::{
    bluetooth::{self, Discovery, Peripheral},
    receiver::{self, Mirror},
};
use nearside::{
    approval::{self, Profiles, Restore, View},
    automation::{self, Job},
    connection::Connection,
    control::{Display, Request},
    inbox::Inbox,
    input::{Mode, Output, SendError, Session, Settings},
    recovery::{Action, Recovery},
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
        mpsc::{self, Receiver, RecvTimeoutError},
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
    bundled: bool,
    receiver_pin: Option<String>,
    pub stream: Option<u64>,
    pub recovering: bool,
    standby: bool,
    pub display: Option<Display>,
    monitor: Option<crate::window_size::Monitor>,
    remembered: bool,
    profile_count: usize,
    pub active_settings: Option<Settings>,
    saved_settings: Option<Settings>,
    attached: bool,
    pub layout_pending: bool,
    bluetooth: bool,
    connection: String,
    sent_mode: Option<Mode>,
    pub available: Subscriptions,
    ticket: u64,
    pub token: Option<u64>,
    error: Option<String>,
}

// Publish the stream handle and its UI state under a single lock. Never hold
// it during a pipe read, a Windows call or a Bluetooth operation.
#[derive(Default)]
struct Snapshot {
    status: Status,
    video: Option<Arc<Video>>,
    receiver_pid: Option<u32>,
}

#[derive(Default)]
struct Shared {
    resumed: AtomicBool,
    gate: Gate,
    inbox: Inbox,
    receiver_start: Mutex<()>,
    snapshot: Mutex<Snapshot>,
}

pub struct Controller {
    pub click_through: AtomicBool,
    pub agent: nearside::agent_session::Hub,
    handle: isize,
    shared: Arc<Shared>,
    stopped: Mutex<Receiver<()>>,
}

impl Controller {
    pub fn start(window: HWND) -> Self {
        let shared = Arc::new(Shared::default());
        shared.snapshot.lock().unwrap().status.bundled = cfg!(feature = "bundled-receiver");
        let (finished, stopped) = mpsc::channel();
        let state = shared.clone();
        let handle = window.0 as isize;
        thread::spawn(move || {
            // Keep synchronous WinRT waits off the WebView's STA.
            if let Err(e) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
                state.inbox.close();
                state.snapshot.lock().unwrap().status.error =
                    Some(format!("Windows Runtime unavailable: {e}"));
                return;
            }
            Worker::default().run(HWND(handle as *mut _), &state);
            unsafe { RoUninitialize() };
            let _ = finished.send(());
        });
        Self {
            agent: Default::default(),
            click_through: AtomicBool::new(false),
            handle,
            shared,
            stopped: Mutex::new(stopped),
        }
    }

    pub fn stamp(&self) -> Stamp {
        self.shared.gate.stamp()
    }

    pub fn focused(&self) -> bool {
        unsafe { GetForegroundWindow().0 as isize == self.handle }
    }

    pub fn agent_window_ready(&self) -> bool {
        receiver::agent_window_ready(HWND(self.handle as *mut _))
    }

    pub fn automate(&self, stamp: Stamp, job: Job) -> Result<(), &'static str> {
        if !self.agent_window_ready() || !job.allows(stamp, self.stamp(), self.live_stream()) {
            return Err("Check agent control and restore the Nearside window.");
        }
        self.shared.inbox.send(stamp, Request::Automation(job))
    }

    pub fn blur(&self) {
        self.shared.gate.blur();
    }

    pub fn pause(&self) {
        self.shared.gate.pause();
    }

    pub fn revoke(&self) {
        self.agent.stop();
        self.shared.gate.revoke();
    }

    pub fn power_changed(&self, resumed: bool) {
        self.revoke();
        if resumed {
            self.shared.resumed.store(true, Ordering::Release);
        }
    }

    pub fn shutdown(&self) {
        self.shared.inbox.close();
        self.revoke();
        // Allow a final lift without waiting indefinitely on an unresponsive driver.
        let _ = self
            .stopped
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_millis(500));
    }

    pub fn stream(&self, id: u64) -> Option<Arc<Video>> {
        let snapshot = self.shared.snapshot.lock().unwrap();
        if snapshot.status.stream != Some(id) {
            return None;
        }
        snapshot.video.clone()
    }

    pub fn audio_source(&self, stream: u64) -> Option<u32> {
        let snapshot = self.shared.snapshot.lock().unwrap();
        if snapshot.status.stream != Some(stream) || !snapshot.status.attached {
            return None;
        }
        snapshot.video.as_ref()?.sender()?;
        snapshot.receiver_pid
    }

    pub fn live_stream(&self) -> Option<u64> {
        let snapshot = self.shared.snapshot.lock().unwrap();
        if !snapshot.status.attached || !snapshot.status.bundled {
            return None;
        }
        snapshot.video.as_ref()?.sender()?;
        snapshot.status.stream
    }

    pub fn status(&self) -> Status {
        let mut status = self.shared.snapshot.lock().unwrap().status.clone();
        if status.display.is_some() {
            status.monitor = crate::window_size::monitor(HWND(self.handle as *mut _));
        }
        status
    }

    pub fn reserve_idle(&self) -> Result<std::sync::MutexGuard<'_, ()>, &'static str> {
        let guard = self
            .shared
            .receiver_start
            .try_lock()
            .map_err(|_| "Receiver busy.")?;
        let status = self.status();
        if status.stream.is_some() || status.recovering {
            return Err("Stop the receiver first.");
        }
        Ok(guard)
    }

    pub fn dispatch(&self, request: Request) -> Result<(), String> {
        request.interrupt(&self.shared.gate, cfg!(feature = "bundled-receiver"));
        if matches!(
            request,
            Request::Disable
                | Request::StopReceiver
                | Request::Forget
                | Request::ForgetDevice { .. }
                | Request::Bluetooth { .. }
        ) {
            self.agent.stop();
        }
        let stamp = self.shared.gate.stamp();
        // Reject background events at arrival as well as immediately before transmission.
        if matches!(
            request,
            Request::Edge { .. }
                | Request::Input { .. }
                | Request::Enable { .. }
                | Request::Reverse { .. }
                | Request::Configure { .. }
        ) && (self.click_through.load(Ordering::Acquire)
            || unsafe { GetForegroundWindow().0 as isize } != self.handle)
        {
            self.blur();
            return Ok(());
        }
        self.shared.inbox.send(stamp, request).map_err(|message| {
            self.revoke();
            message.into()
        })
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.revoke();
        self.shared.inbox.close();
    }
}

#[derive(Default)]
struct Worker {
    crossing: nearside::edge::Crossing,
    profiles: Profiles,
    restore: Restore,
    receiver: Option<ReceiverProcess>,
    link_retry: Option<Recovery>,
    recovery: Option<Recovery>,
    network: crate::diagnostics::Network,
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
    agent: Option<(&'a Job, Option<u64>)>,
}

impl Sender<'_> {
    fn current(&self) -> bool {
        let current = self.gate.stamp();
        match self.agent {
            Some((job, stream)) => job.allows(self.stamp, current, stream),
            None => self.stamp == current,
        }
    }
}

impl Output for Sender<'_> {
    fn wait_until(&self, deadline: Instant) {
        while self.current() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            thread::sleep(remaining.min(Duration::from_millis(5)));
        }
    }

    fn send(&self, report: Report, bytes: &[u8], release: bool) -> Result<(), SendError> {
        match self
            .bluetooth
            .notify(self.revision, report, bytes, release, || {
                if release {
                    return true;
                }
                let ready = if self.agent.is_some() {
                    self.mirror.agent_ready()
                } else {
                    self.mirror.focused()
                };
                ready && self.current()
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
            Err(error) => Err(SendError::Transport(bluetooth::message(error))),
        }
    }
}

impl Worker {
    fn pause(&mut self, gate: &Gate, stamp: Stamp) {
        self.crossing = Default::default();
        if let (Some(s), Some(mirror), Some(bluetooth), Some(revision)) = (
            &mut self.session,
            &self.mirror,
            &self.bluetooth,
            self.discovery.revision,
        ) {
            let sender = Sender {
                agent: None,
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
            } else if s.stamp.token == stamp.token {
                s.stamp = stamp;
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
        } else if stamp != s.stamp || !self.mirror.as_ref().is_some_and(Mirror::focused) {
            self.pause(gate, stamp);
        }
    }

    fn target(&self) -> Option<[u8; 32]> {
        let sender = self.receiver.as_ref()?.video.sender()?;
        Some(approval::target(sender, self.discovery.device.as_deref()?))
    }

    fn saved_settings(&self) -> Option<Settings> {
        let display = self.status.display.as_ref()?;
        Some(self.profiles.find(self.target())?.settings(display.view))
    }

    fn remember(&mut self, settings: Settings) -> Result<(), String> {
        let target = self
            .target()
            .ok_or("Check the mirrored phone and Bluetooth pairing.")?;
        let display = self.status.display.as_ref().ok_or("No live picture.")?;
        let approval = self.profiles.updated(target, display.view, settings);
        approval
            .save()
            .map_err(|e| format!("Cannot save control settings: {e}"))?;
        self.profiles = approval;
        Ok(())
    }

    fn start_receiver(&mut self, bluetooth: bool, restore: bool) -> Result<(), String> {
        // Establish a fresh baseline after an explicit stop or a network move.
        self.network.poll(true);
        self.receiver = Some(receiver::start_bundled()?);
        self.status.ticket += 1;
        self.status.stream = Some(self.status.ticket);
        if restore && self.profiles.count() > 0 {
            self.restore = Restore::begin(Instant::now());
        }
        if bluetooth {
            self.bluetooth = Some(Peripheral::start().map_err(bluetooth::message)?);
        }
        Ok(())
    }

    fn recover(&mut self, shared: &Shared) {
        if let Some(retry) = &mut self.link_retry {
            match retry.tick(Instant::now(), self.bluetooth.is_some(), true) {
                Action::Wait => {}
                Action::Expire => self.link_retry = None,
                Action::Start => match Peripheral::start() {
                    Ok(link) => {
                        self.bluetooth = Some(link);
                        self.status.error = None;
                    }
                    Err(e) => self.status.error = Some(bluetooth::message(e)),
                },
            }
        }
        let Some(recovery) = &mut self.recovery else {
            return;
        };
        let bluetooth = recovery.bluetooth;
        match recovery.tick(
            Instant::now(),
            self.receiver.is_some(),
            !self.network.offline,
        ) {
            Action::Wait => {}
            Action::Expire => {
                self.recovery = None;
                self.disconnect(&shared.gate);
                self.status.error =
                    Some("Reconnect timed out. Choose Connect iPhone to try again.".into());
            }
            Action::Start => {
                self.status.error = self.start_receiver(bluetooth, false).err();
            }
        }
    }

    fn disconnect(&mut self, gate: &Gate) {
        self.link_retry = None;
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

    fn plan_recovery(&mut self) {
        if self.recovery.is_some() {
            return;
        }
        if crate::preferences::standby_enabled() {
            self.recovery = Some(Recovery::standby(Instant::now()));
        } else if crate::preferences::recovery_enabled() {
            self.recovery = Some(Recovery::new(Instant::now(), self.bluetooth.is_some()));
        }
    }

    fn refresh(&mut self, gate: &Gate) {
        if let Some(receiver) = &mut self.receiver {
            let failure = receiver.check().err();
            if receiver.video.ended() || failure.is_some() {
                if self.mirror.is_some() {
                    self.plan_recovery();
                }
                self.disconnect(gate);
                self.status.error = failure;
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
                if next.revision.is_some() {
                    self.link_retry = None;
                }
                self.discovery = next;
                self.restore_control(gate);
            }
            Err(e) => self.bluetooth_failed(gate, bluetooth::message(e)),
        }
    }

    fn bluetooth_failed(&mut self, gate: &Gate, message: String) {
        if self.mirror.is_some()
            && self.receiver.is_some()
            && crate::preferences::recovery_enabled()
        {
            self.link_retry
                .get_or_insert_with(|| Recovery::new(Instant::now(), true));
        }
        self.restore.cancel();
        self.stop(gate);
        self.bluetooth = None;
        self.discovery = Discovery::default();
        self.status.ticket += 1;
        self.status.error = Some(message);
    }

    fn automate(&mut self, gate: &Gate, stamp: Stamp, job: &Job) -> Result<(), &'static str> {
        let (Some(s), Some(mirror), Some(bluetooth), Some(revision), Some(display)) = (
            &mut self.session,
            &self.mirror,
            &self.bluetooth,
            self.discovery.revision,
            &self.status.display,
        ) else {
            return Err("Control is unavailable.");
        };
        if !s.stamp.same_context(stamp)
            || display.revision != job.revision
            || !mirror.agent_ready()
            || !job.allows(stamp, gate.stamp(), self.status.stream)
        {
            return Err("Control paused or display changed. Check status.");
        }
        let steps = job
            .call
            .plan(display, mirror.preview, s, self.discovery.available)?;
        let sender = Sender {
            agent: Some((job, self.status.stream)),
            mode: s.settings.mode,
            last_gesture: &self.last_gesture,
            gate,
            mirror,
            bluetooth,
            revision,
            stamp,
        };
        match automation::execute(steps, s, &sender) {
            Ok(()) => Ok(()),
            Err(SendError::Interrupted) => Err("Interrupted. Check the phone before continuing."),
            Err(SendError::Transport(e)) => {
                self.status.error = Some(e);
                gate.revoke();
                Err("Bluetooth failed. Check the phone before continuing.")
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
            Request::Automation(_)
                | Request::Edge { .. }
                | Request::Input { .. }
                | Request::Layout { .. }
                | Request::Blur
                | Request::Pause
        ) {
            self.status.error = None;
        }
        match request {
            Request::Automation(job) => {
                let result = self.automate(gate, stamp, &job);
                let _ = job.done.send(result);
            }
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
            Request::Volume { stream, percent } => {
                if self.status.stream == Some(stream)
                    && self.mirror.is_some()
                    && let Some(receiver) = &mut self.receiver
                    && let Err(error) = receiver.volume(percent)
                {
                    self.status.error = Some(error);
                }
            }
            Request::Standby(enabled) => {
                if self.status.bundled && self.mirror.is_none() {
                    if enabled && self.receiver.is_none() && self.recovery.is_none() {
                        self.recovery = Some(Recovery::standby(Instant::now()));
                    } else if !enabled && self.recovery.as_ref().is_some_and(Recovery::is_standby) {
                        self.recovery = None;
                        self.disconnect(gate);
                    }
                }
            }
            Request::StartReceiver => {
                if !self.status.bundled || self.mirror.is_some() || self.receiver.is_some() {
                    return Err("Receiver cannot start in this state.".into());
                }
                self.recovery = None;
                self.start_receiver(true, true)?;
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
                let from_tray = self.recovery.as_ref().is_some_and(Recovery::is_standby);
                self.mirror = Some(Mirror::video(window, video, width, height)?);
                self.recovery = None;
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
                if from_tray {
                    // Show only after authenticated video, without stealing keyboard focus.
                    use windows::Win32::UI::WindowsAndMessaging::{
                        IsIconic, IsWindowVisible, SW_SHOWNOACTIVATE, ShowWindowAsync,
                    };
                    unsafe {
                        if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
                            let _ = ShowWindowAsync(window, SW_SHOWNOACTIVATE);
                        }
                    }
                    match Peripheral::start() {
                        Ok(link) => self.bluetooth = Some(link),
                        Err(e) => self.status.error = Some(bluetooth::message(e)),
                    }
                }
                self.refresh(gate);
                let settings = self.saved_settings();
                if let Some(session) = &mut self.session
                    && !session.change_view(settings, self.discovery.available)
                {
                    self.stop(gate);
                }
            }
            Request::VideoFailed { stream } => {
                if self.status.stream == Some(stream) {
                    self.recovery = None;
                    self.disconnect(gate);
                }
            }
            Request::StopReceiver => {
                self.recovery = None;
                self.disconnect(gate)
            }
            Request::Forget | Request::ForgetDevice { .. } => {
                self.restore.cancel();
                self.stop(gate);
                let next = if let Request::ForgetDevice { ticket } = request {
                    if ticket != self.status.ticket {
                        return Err("Device changed. Check the mirror.".into());
                    }
                    self.profiles
                        .without(self.target().ok_or("Device disconnected.")?)
                } else {
                    Profiles::default()
                };
                next.save()
                    .map_err(|e| format!("Cannot remove approval: {e}"))?;
                self.profiles = next;
                self.status.ticket += 1;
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
                self.link_retry = None;
                if let Some(recovery) = &mut self.recovery {
                    recovery.bluetooth = start;
                }
                self.restore.cancel();
                self.bluetooth = None;
                self.discovery = Discovery::default();
                self.status.ticket += 1;
                if start {
                    self.bluetooth = Some(Peripheral::start().map_err(bluetooth::message)?);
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
            Request::Blur | Request::Pause => {}
            Request::Disable => {
                self.restore.cancel();
                self.stop(gate);
            }
            Request::Edge { token, side, .. } => {
                if let (Some(s), Some(mirror)) = (&self.session, &self.mirror)
                    && self.status.bundled
                    && token == stamp.token
                    && stamp == s.stamp
                    && let Some(picture) = s.idle_pointer()
                    && gate.allows(stamp, mirror.focused(), false)
                {
                    crate::window_size::cross_edge(
                        window,
                        &mut self.crossing,
                        side,
                        picture,
                        || gate.allows(stamp, mirror.focused(), false),
                    )
                    .map_err(|_| "Cannot move the pointer. Enable control again to retry.")?;
                } else {
                    self.crossing = Default::default();
                }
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
                        agent: None,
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

    fn run(mut self, window: HWND, shared: &Shared) {
        self.status.bundled = cfg!(feature = "bundled-receiver");
        if self.status.bundled {
            self.profiles = Profiles::load();
            self.network.observe();
        }
        let gate = &shared.gate;
        let mut last = Instant::now();
        loop {
            // The inbox wakes immediately for commands. Only an active input
            // session needs frequent foreground checks between commands.
            let wait = if self.session.is_some() {
                Duration::from_millis(40)
            } else if self.receiver.is_some()
                || self.bluetooth.is_some()
                || self.recovery.is_some()
                || self.mirror.is_some()
            {
                Duration::from_millis(400).saturating_sub(last.elapsed())
            } else {
                Duration::from_secs(1)
            };
            let message = shared.inbox.recv_timeout(wait);
            // Hold through publish so installation never sees a stale idle snapshot.
            let _starting = if matches!(
                message,
                Ok((_, Request::StartReceiver | Request::Standby(true)))
            ) {
                match shared.receiver_start.try_lock() {
                    Ok(guard) => Some(guard),
                    Err(_) => {
                        self.status.error = Some("An update is in progress.".into());
                        self.publish(shared);
                        continue;
                    }
                }
            } else {
                None
            };
            let previous = Connection::from_status(
                self.status.attached,
                self.status.recovering && !self.status.standby,
            );
            let explicit_stop = matches!(message, Ok((_, Request::StopReceiver)));
            let resumed = shared.resumed.swap(false, Ordering::AcqRel);
            if (self.receiver.is_some() || self.recovery.is_some())
                && (resumed || last.elapsed() >= Duration::from_millis(400))
            {
                let moved = self.network.poll(resumed);
                if self.receiver.is_some() && (resumed || moved || self.network.offline) {
                    self.plan_recovery();
                    if self.recovery.is_none() {
                        self.status.error =
                            Some("Connection interrupted. Connect again when online.".into());
                    }
                    self.disconnect(gate);
                }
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
            // A timed-out notification may still complete. Retire this link
            // even if the neutral report retry succeeded.
            if self.bluetooth.as_ref().is_some_and(Peripheral::timed_out) {
                self.bluetooth_failed(gate, bluetooth::TIMEOUT_MESSAGE.into());
            }
            if last.elapsed() >= Duration::from_millis(400) {
                self.refresh(gate);
                self.recover(shared);
                last = Instant::now();
            }
            self.publish(shared);
            let next = Connection::from_status(
                self.status.attached,
                self.status.recovering && !self.status.standby,
            );
            if self.status.bundled
                && !explicit_stop
                && let Some(message) = previous.message(next)
                && unsafe { GetForegroundWindow() } != window
            {
                crate::notifications::notify(message);
            }
        }
        self.stop(gate);
        self.receiver = None;
    }

    fn publish(&mut self, shared: &Shared) {
        self.status.standby = self.recovery.as_ref().is_some_and(Recovery::is_standby);
        self.status.recovering = self.recovery.is_some();
        self.status.attached = self.mirror.is_some();
        self.status.layout_pending =
            self.status.bundled && self.mirror.as_ref().is_some_and(|m| !m.layout_ready());
        self.status.profile_count = self.profiles.count();
        self.status.remembered = self.profiles.count() > 0;
        self.status.saved_settings = self.saved_settings();
        if self.session.is_none() || self.status.layout_pending {
            self.last_gesture.set(None);
        }
        self.status.sent_mode = self
            .last_gesture
            .get()
            .filter(|(_, t)| t.elapsed() < Duration::from_secs(1))
            .map(|(mode, _)| mode);
        self.status.active_settings = self.session.as_ref().map(|s| s.settings);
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
        let mut snapshot = shared.snapshot.lock().unwrap();
        snapshot.status.clone_from(&self.status);
        snapshot.receiver_pid = self.receiver.as_ref().map(ReceiverProcess::pid);
        snapshot.video = self.receiver.as_ref().map(|r| r.video.clone());
    }
}
