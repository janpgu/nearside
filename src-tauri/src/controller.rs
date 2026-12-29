use crate::{
    bluetooth::{self, Peripheral},
    receiver::{self, Mirror},
};
use nearside::{
    approval::{self, Profiles, Restore, View},
    automation::{self, Job},
    connection::Connection,
    control::{Display, Request},
    edge::Edge,
    geometry::Rect,
    inbox::Inbox,
    input::{Input, Mode, Output, SendError, Session, Settings},
    link::Discovery,
    listener::{End, Listener},
    policy::{self, Conditions, Upkeep},
    recovery::{Action, Recovery},
    reports::{Report, Subscriptions},
    runtime::ReceiverProcess,
    safety::{Gate, Stamp},
    video::Video,
};
use serde::Serialize;
use std::{
    cell::Cell,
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
    UI::WindowsAndMessaging::{
        GetForegroundWindow, IsIconic, IsWindowVisible, SW_SHOWNOACTIVATE, ShowWindowAsync,
    },
};

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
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

fn foreground(window: HWND) -> bool {
    // SAFETY: The call takes no arguments. Its handle is only compared, so it
    // may be null or refer to a window that closes meanwhile.
    unsafe { GetForegroundWindow() == window }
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
        let (finished, stopped) = mpsc::channel();
        let state = shared.clone();
        let handle = window.0 as isize;
        thread::spawn(move || {
            // Keep synchronous WinRT waits off the WebView's STA.
            // SAFETY: This thread is new, so it has no apartment yet. A successful
            // call is balanced below, on the same thread.
            if let Err(e) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
                state.inbox.close();
                state.snapshot.lock().unwrap().status.error =
                    Some(format!("Windows Runtime unavailable: {e}"));
                return;
            }
            Worker::default().run(HWND(handle as *mut _), &state);
            // SAFETY: RoInitialize succeeded on this thread. `run` consumed the
            // worker, so the Bluetooth objects it owned are already released.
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
        foreground(HWND(self.handle as *mut _))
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

    pub fn display_key(&self, stream: u64) -> Option<String> {
        let snapshot = self.shared.snapshot.lock().unwrap();
        let status = &snapshot.status;
        if status.stream != Some(stream) {
            return None;
        }
        Some(status.display.as_ref()?.key.clone())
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
        if !snapshot.status.attached {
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

    pub fn dispatch(&self, mut request: Request) -> Result<(), String> {
        request.interrupt(&self.shared.gate);
        if policy::stops_agent(&request) {
            self.agent.stop();
        }
        let stamp = self.shared.gate.stamp();
        // Reject background events at arrival as well as immediately before transmission.
        if policy::needs_foreground(&request)
            && (self.click_through.load(Ordering::Acquire) || !self.focused())
        {
            self.blur();
            return Ok(());
        }
        if let Request::Input {
            input: Input::PasteWindows { sequence, .. },
            ..
        } = &mut request
        {
            // A queued paste must never pick up something copied after Ctrl+V.
            *sequence = clipboard_sequence();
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

fn clipboard_sequence() -> u32 {
    // SAFETY: No handles or pointers are passed.
    unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}

fn paste_steps(
    window: HWND,
    sequence: u32,
    layout: Option<&str>,
) -> Result<Vec<automation::Step>, &'static str> {
    let changed = "Clipboard changed. Press Ctrl+V again.";
    if sequence == 0 || clipboard_sequence() != sequence {
        return Err(changed);
    }
    let text = arboard::Clipboard::new()
        .and_then(|mut c| c.get_text())
        .map_err(|_| "Copy plain text on Windows first.")?;
    if clipboard_sequence() != sequence {
        return Err(changed);
    }
    crate::keyboard::windows::paste(window, layout, &text)
}

fn show_inactive(window: HWND) {
    // SAFETY: These calls take the handle by value and access no memory through
    // it. Windows rejects the handle of a window that has already closed.
    unsafe {
        if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
            let _ = ShowWindowAsync(window, SW_SHOWNOACTIVATE);
        }
    }
}

#[derive(Default)]
struct Worker {
    crossing: nearside::edge::Crossing,
    profiles: Profiles,
    restore: Restore,
    receiver: Listener<Mirror>,
    link_retry: Option<Recovery>,
    network: crate::diagnostics::Network,
    session: Option<Session>,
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
                if release && report.ends_gesture(bytes) {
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
            self.receiver.mirror(),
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
        let mirror = self.receiver.mirror();
        match policy::upkeep(
            s.stamp,
            stamp,
            mirror.is_some_and(Mirror::current),
            mirror.is_some_and(Mirror::focused),
        ) {
            Upkeep::Keep => {}
            Upkeep::Pause => self.pause(gate, stamp),
            Upkeep::Stop => self.stop(gate),
        }
    }

    fn target(&self) -> Option<[u8; 32]> {
        let sender = self.receiver.process()?.video.sender()?;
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

    fn start_receiver(&mut self) -> Result<(), String> {
        let retry = self.receiver.recovery();
        let restore = retry.is_none();
        let bluetooth = retry.is_none_or(|plan| plan.bluetooth);
        // Establish a fresh baseline after an explicit stop or a network move.
        self.network.poll(true, false);
        self.receiver.started(receiver::start()?)?;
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
        match self.receiver.tick(Instant::now(), !self.network.offline) {
            Action::Wait => {}
            Action::Expire => {
                self.disconnect(&shared.gate, End::Stop);
                self.status.error =
                    Some("Reconnect timed out. Choose Connect iPhone to try again.".into());
            }
            Action::Start => {
                self.status.error = self.start_receiver().err();
            }
        }
    }

    fn disconnect(&mut self, gate: &Gate, reason: End) {
        self.link_retry = None;
        self.stop(gate);
        self.restore.cancel();
        self.receiver.end(reason, || {
            policy::recovery(
                Instant::now(),
                crate::preferences::standby_enabled(),
                crate::preferences::recovery_enabled(),
                self.bluetooth.is_some(),
            )
        });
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
        let (Some(mirror), Some(_)) = (self.receiver.mirror(), self.discovery.revision) else {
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
        if let Listener::Live(receiver, _) | Listener::Listening(receiver, _) = &mut self.receiver {
            let failure = receiver.check().err();
            if receiver.video.ended() || failure.is_some() {
                self.disconnect(gate, End::StreamLost);
                self.status.error = failure;
                return;
            }
        }
        let Some(bluetooth) = &mut self.bluetooth else {
            return;
        };
        match bluetooth.refresh() {
            Ok(next) => {
                if self.discovery.changed(&next) {
                    self.restore.changed(Instant::now());
                    self.stop(gate);
                    self.status.ticket += 1;
                }
                if self.discovery.replaced(&next) {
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
        if self.receiver.mirror().is_some() && crate::preferences::recovery_enabled() {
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
            self.receiver.mirror(),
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
        if !request.current_for(self.status.display.as_ref(), self.status.stream) {
            return Ok(());
        }
        if policy::clears_error(&request) {
            self.status.error = None;
        }
        match request {
            Request::Automation(job) => {
                let result = self.automate(gate, stamp, &job);
                let _ = job.done.send(result);
            }
            Request::Layout { area, viewport, .. } => self.layout(area, viewport),
            Request::Volume { percent, .. } => {
                if let Listener::Live(receiver, _) = &mut self.receiver
                    && let Err(error) = receiver.volume(percent)
                {
                    self.status.error = Some(error);
                }
            }
            Request::Standby(enabled) => self.standby(gate, enabled),
            Request::StartReceiver => {
                if self.receiver.process().is_some() {
                    return Err("Receiver cannot start in this state.".into());
                }
                self.receiver = Listener::Stopped;
                self.start_receiver()?;
            }
            Request::Picture {
                inner,
                width,
                height,
                ..
            } => self.picture(window, gate, inner, width, height)?,
            Request::VideoFailed { .. } => self.disconnect(gate, End::StreamLost),
            Request::StopReceiver => self.disconnect(gate, End::Stop),
            Request::Forget => self.forget(gate, None)?,
            Request::ForgetDevice { ticket } => self.forget(gate, Some(ticket))?,
            Request::Bluetooth { start } => self.share_bluetooth(gate, start)?,
            Request::Enable { ticket, settings } => self.enable(gate, stamp, ticket, settings)?,
            Request::Reverse { .. } | Request::Configure { .. } => {
                self.change_settings(gate, stamp, &request)?
            }
            // The message wakes the worker. sync_focus already handled the latest blur.
            Request::Blur | Request::Pause => {}
            Request::Disable => {
                self.restore.cancel();
                self.stop(gate);
            }
            Request::Edge { token, side, .. } => self.edge(window, gate, stamp, token, side)?,
            Request::Input { token, input, .. } => self.input(window, gate, stamp, token, input)?,
        }
        Ok(())
    }

    fn layout(&mut self, area: Rect, viewport: Rect) {
        self.restore.changed(Instant::now());
        if let Listener::Live(_, m) = &mut self.receiver {
            m.layout(area, viewport);
            // dispatch paused the gesture before the mapping changed.
            if let Some(session) = &mut self.session {
                session.remap(m.preview);
            }
        }
    }

    fn standby(&mut self, gate: &Gate, enabled: bool) {
        if enabled && matches!(self.receiver, Listener::Stopped) {
            self.receiver = Listener::Waiting(Recovery::standby(Instant::now()));
        } else if !enabled && self.receiver.recovery().is_some_and(Recovery::is_standby) {
            self.disconnect(gate, End::Stop);
        }
    }

    fn picture(
        &mut self,
        window: HWND,
        gate: &Gate,
        inner: bool,
        width: i32,
        height: i32,
    ) -> Result<(), String> {
        let video = self
            .receiver
            .process()
            .ok_or("Receiver stopped.")?
            .video
            .clone();
        self.restore.changed(Instant::now());
        let key = policy::display_key(video.sender().ok_or("Video source unavailable.")?);
        let from_tray = self.receiver.recovery().is_some_and(Recovery::is_standby);
        self.receiver
            .picture(Mirror::video(window, video, width, height)?);
        self.status.ticket += 1;
        self.status.display = Some(Display {
            revision: self.status.ticket,
            view: View::new(inner, width > height),
            key,
            width,
            height,
        });
        if from_tray {
            // Show only after authenticated video, without stealing keyboard focus.
            show_inactive(window);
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
        Ok(())
    }

    /// Remove the approval of the device shown under `ticket`, or all approvals.
    fn forget(&mut self, gate: &Gate, ticket: Option<u64>) -> Result<(), String> {
        self.restore.cancel();
        self.stop(gate);
        let next = if let Some(ticket) = ticket {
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
        Ok(())
    }

    fn share_bluetooth(&mut self, gate: &Gate, start: bool) -> Result<(), String> {
        self.link_retry = None;
        if let Some(recovery) = self.receiver.recovery_mut() {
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
        Ok(())
    }

    fn conditions(&self, gate: &Gate, stamp: Stamp, mirror: &Mirror) -> Conditions<'_> {
        Conditions {
            permitted: gate.allows(stamp, mirror.focused(), false),
            ticket: self.status.ticket,
            discovery: &self.discovery,
        }
    }

    fn enable(
        &mut self,
        gate: &Gate,
        stamp: Stamp,
        ticket: u64,
        settings: Settings,
    ) -> Result<(), String> {
        self.restore.cancel();
        self.refresh(gate);
        let Some(mirror) = self.receiver.mirror() else {
            return Err("Wait for the first frame.".into());
        };
        if !self
            .conditions(gate, stamp, mirror)
            .enable(self.session.as_ref(), ticket, settings)
        {
            return Err("Check the focused mirror and paired phone, then enable again.".into());
        }
        let preview = mirror.preview;
        self.remember(settings)?;
        self.session = Some(Session::new(stamp, settings, preview));
        Ok(())
    }

    fn change_settings(
        &mut self,
        gate: &Gate,
        stamp: Stamp,
        request: &Request,
    ) -> Result<(), String> {
        self.refresh(gate);
        let (Some(session), Some(mirror)) = (&self.session, self.receiver.mirror()) else {
            return Ok(());
        };
        let approved = self.saved_settings().is_some();
        let Some(settings) = self
            .conditions(gate, stamp, mirror)
            .change(session, stamp, approved, request)
        else {
            return Ok(());
        };
        let preview = mirror.preview;
        self.remember(settings)?;
        if let Some(session) = &mut self.session {
            session.settings = settings;
            session.remap(preview);
        }
        Ok(())
    }

    fn edge(
        &mut self,
        window: HWND,
        gate: &Gate,
        stamp: Stamp,
        token: u64,
        side: Edge,
    ) -> Result<(), String> {
        if let (Some(s), Some(mirror)) = (&self.session, self.receiver.mirror())
            && s.accepts(stamp, token)
            && let Some(picture) = s.idle_pointer()
            && gate.allows(stamp, mirror.focused(), false)
        {
            crate::window_size::cross_edge(window, &mut self.crossing, side, picture, || {
                gate.allows(stamp, mirror.focused(), false)
            })
            .map_err(|_| "Cannot move the pointer. Enable control again to retry.")?;
        } else {
            self.crossing = Default::default();
        }
        Ok(())
    }

    fn input(
        &mut self,
        window: HWND,
        gate: &Gate,
        stamp: Stamp,
        token: u64,
        input: Input,
    ) -> Result<(), String> {
        if let (Some(s), Some(mirror), Some(bluetooth), Some(revision)) = (
            &mut self.session,
            self.receiver.mirror(),
            &self.bluetooth,
            self.discovery.revision,
        ) && s.accepts(stamp, token)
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
            let result = if let Input::PasteWindows { sequence, layout } = input {
                if s.busy() || !self.discovery.available[Report::Keyboard as usize - 1] {
                    return Ok(());
                }
                self.status.error = None;
                match paste_steps(window, sequence, layout.as_deref()) {
                    Ok(steps) => automation::execute(steps, s, &sender),
                    Err(message) => {
                        self.status.error = Some(message.into());
                        return Ok(());
                    }
                }
            } else {
                s.handle(input, &sender)
            };
            match result {
                Ok(()) => {}
                Err(SendError::Interrupted) => self.pause(gate, gate.stamp()),
                Err(SendError::Transport(e)) => return Err(e),
            }
        }
        Ok(())
    }

    fn run(mut self, window: HWND, shared: &Shared) {
        self.profiles = Profiles::load();
        self.network.observe();
        let gate = &shared.gate;
        let mut last = Instant::now();
        loop {
            let wait = policy::poll_interval(
                self.session.is_some(),
                !matches!(self.receiver, Listener::Stopped) || self.bluetooth.is_some(),
                last.elapsed(),
            );
            let message = shared.inbox.recv_timeout(wait);
            // Hold through publish so installation never sees a stale idle snapshot.
            let _starting = if message
                .as_ref()
                .is_ok_and(|(_, request)| policy::starts_receiver(request))
            {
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
            if !matches!(self.receiver, Listener::Stopped)
                && (resumed || last.elapsed() >= Duration::from_millis(400))
            {
                let moved = self.network.poll(resumed, self.receiver.mirror().is_some());
                if self.receiver.process().is_some() && (resumed || moved || self.network.offline) {
                    self.disconnect(gate, End::NetworkChanged);
                    if self.receiver.recovery().is_none() {
                        self.status.error =
                            Some("Connection interrupted. Connect again when online.".into());
                    }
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
            if !explicit_stop
                && let Some(message) = previous.message(next)
                && !foreground(window)
            {
                crate::notifications::notify(message);
            }
        }
        self.stop(gate);
        self.receiver = Listener::Stopped;
    }

    fn publish(&mut self, shared: &Shared) {
        self.status.standby = self.receiver.recovery().is_some_and(Recovery::is_standby);
        self.status.recovering = self.receiver.recovery().is_some();
        self.status.attached = self.receiver.mirror().is_some();
        self.status.layout_pending = self.receiver.mirror().is_some_and(|m| !m.layout_ready());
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
            .process()
            .filter(|_| !self.status.attached)
            .map(|r| r.pin.clone());
        self.status.bluetooth = self.bluetooth.is_some();
        self.status.connection.clone_from(&self.discovery.message);
        self.status.available = self.discovery.subscriptions();
        self.status.token = self.session.as_ref().map(|s| s.stamp.token);
        let mut snapshot = shared.snapshot.lock().unwrap();
        snapshot.status.clone_from(&self.status);
        snapshot.receiver_pid = self.receiver.process().map(ReceiverProcess::pid);
        snapshot.video = self.receiver.process().map(|r| r.video.clone());
    }
}

#[cfg(test)]
mod contract;
