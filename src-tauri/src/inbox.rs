use crate::{control::Request, safety::Stamp};
use std::{
    collections::VecDeque,
    sync::{Condvar, Mutex, mpsc::RecvTimeoutError},
    time::Duration,
};

const CAPACITY: usize = 12;

#[derive(Default)]
struct Pending {
    closed: bool,
    queue: VecDeque<(Stamp, Request)>,
}

/// One Windows worker consumes requests. Never block the UI behind a Bluetooth
/// operation, and keep room for one disable and one disconnect under load.
#[derive(Default)]
pub struct Inbox {
    pending: Mutex<Pending>,
    ready: Condvar,
}

impl Inbox {
    pub fn send(&self, stamp: Stamp, request: Request) -> Result<(), &'static str> {
        let mut pending = self.pending.lock().unwrap();
        if pending.closed {
            return Err("Windows worker unavailable. Restart Nearside.");
        }
        let queue = &mut pending.queue;
        match request {
            // An explicit forget must still reach disk even if we disconnect.
            Request::StopReceiver => {
                queue.retain(|(_, r)| matches!(r, Request::Forget | Request::ForgetDevice { .. }))
            }
            Request::Disable => queue.retain(|(_, r)| {
                !matches!(
                    r,
                    Request::Disable
                        | Request::Enable { .. }
                        | Request::Edge { .. }
                        | Request::Input { .. }
                        | Request::Automation(_)
                        | Request::Configure { .. }
                        | Request::Reverse { .. }
                )
            }),
            // Blur and pause already invalidated the stamp at dispatch. A full
            // queue means the worker is awake. Edge samples are disposable.
            Request::Edge { .. } | Request::Blur | Request::Pause if queue.len() >= CAPACITY => {
                return Ok(());
            }
            _ if queue.len() >= CAPACITY => {
                return Err("Input stopped. The Windows worker is busy.");
            }
            _ => {}
        }
        queue.push_back((stamp, request));
        self.ready.notify_one();
        Ok(())
    }

    pub fn recv_timeout(&self, timeout: Duration) -> Result<(Stamp, Request), RecvTimeoutError> {
        let (mut pending, _) = self
            .ready
            .wait_timeout_while(self.pending.lock().unwrap(), timeout, |p| {
                !p.closed && p.queue.is_empty()
            })
            .unwrap();
        if pending.closed {
            return Err(RecvTimeoutError::Disconnected);
        }
        pending.queue.pop_front().ok_or(RecvTimeoutError::Timeout)
    }

    pub fn close(&self) {
        self.pending.lock().unwrap().closed = true;
        self.ready.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Input;

    #[test]
    fn disconnect_preempts_saturated_input_but_preserves_forget() {
        let q = Inbox::default();
        let send = |r| q.send(Stamp::default(), r);
        send(Request::Forget).unwrap();
        for _ in 1..CAPACITY {
            send(Request::Input {
                revision: Some(1),
                token: 1,
                input: Input::Up,
            })
            .unwrap();
        }
        assert!(send(Request::StartReceiver).is_err());
        send(Request::StopReceiver).unwrap();
        send(Request::StopReceiver).unwrap();
        assert!(matches!(
            q.recv_timeout(Duration::ZERO),
            Ok((_, Request::Forget))
        ));
        assert!(matches!(
            q.recv_timeout(Duration::ZERO),
            Ok((_, Request::StopReceiver))
        ));
        assert!(matches!(
            q.recv_timeout(Duration::ZERO),
            Err(RecvTimeoutError::Timeout)
        ));
    }

    #[test]
    fn escape_survives_a_full_queue_and_cancels_pending_enable() {
        let q = Inbox::default();
        let send = |r| q.send(Stamp::default(), r);
        for _ in 0..CAPACITY {
            send(Request::Volume {
                stream: 1,
                percent: 42,
            })
            .unwrap();
        }
        send(Request::Edge {
            side: crate::edge::Edge::Left,
            token: 1,
            revision: 1,
        })
        .unwrap();
        for _ in 0..100 {
            send(Request::Disable).unwrap();
        }
        for _ in 0..CAPACITY {
            assert!(matches!(
                q.recv_timeout(Duration::ZERO),
                Ok((_, Request::Volume { .. }))
            ));
        }
        send(Request::Enable {
            ticket: 1,
            settings: crate::input::Settings::for_view(false),
        })
        .unwrap();
        send(Request::Disable).unwrap();
        assert!(matches!(
            q.recv_timeout(Duration::ZERO),
            Ok((_, Request::Disable))
        ));
        assert!(matches!(
            q.recv_timeout(Duration::ZERO),
            Err(RecvTimeoutError::Timeout)
        ));
    }

    #[test]
    fn closing_discards_queued_work_and_rejects_new_commands() {
        let q = Inbox::default();
        q.send(Stamp::default(), Request::StartReceiver).unwrap();
        q.close();
        assert!(matches!(
            q.recv_timeout(Duration::ZERO),
            Err(RecvTimeoutError::Disconnected)
        ));
        assert!(q.send(Stamp::default(), Request::StartReceiver).is_err());
    }
}
