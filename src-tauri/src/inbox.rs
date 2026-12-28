use crate::{control::Request, input::Input, safety::Stamp};
use std::{
    collections::VecDeque,
    sync::{Condvar, Mutex, mpsc::RecvTimeoutError},
    time::Duration,
};

const CAPACITY: usize = 12;
// Merging leaves at most one current move on each side of other work.
const MOVES: usize = CAPACITY + 1;

fn is_move(request: &Request) -> bool {
    matches!(
        request,
        Request::Input {
            input: Input::Move { .. },
            ..
        }
    )
}

/// Points are absolute positions, and pointer mode derives its motion from the
/// last point the worker handled. The newest of two adjacent moves therefore
/// carries the motion of both, as long as they share a focus period, a consent
/// token and a picture.
fn supersedes((stamp, next): &(Stamp, Request), (queued, last): &(Stamp, Request)) -> bool {
    match (next, last) {
        (
            Request::Input {
                revision,
                token,
                input: Input::Move { .. },
            },
            Request::Input {
                revision: last_revision,
                token: last_token,
                input: Input::Move { .. },
            },
        ) => stamp == queued && revision == last_revision && token == last_token,
        _ => false,
    }
}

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
        let message = (stamp, request);
        if let Some(last) = queue.back_mut()
            && supersedes(&message, last)
        {
            *last = message;
            return Ok(());
        }
        // Moves must neither use up the room for a press or release nor revoke
        // control when other work fills the queue.
        let moves = queue.iter().filter(|(_, r)| is_move(r)).count();
        let full = queue.len() - moves >= CAPACITY;
        match &message.1 {
            // Only moves from outdated focus periods can pile up this far.
            request if is_move(request) => {
                if moves >= MOVES {
                    return Ok(());
                }
            }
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
            Request::Edge { .. } | Request::Blur | Request::Pause if full => {
                return Ok(());
            }
            // Fail closed: losing a press or a release would change the gesture.
            _ if full => {
                return Err("Input stopped. The Windows worker is busy.");
            }
            _ => {}
        }
        queue.push_back(message);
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
    use crate::{
        automation::{Call, execute},
        control::Display,
        geometry::{Point, Rect},
        input::{Mode, Output, SendError, Session, Settings},
        reports::Report,
        safety::Gate,
    };
    use std::{
        cell::{Cell, RefCell},
        time::Instant,
    };

    fn input(input: Input) -> Request {
        Request::Input {
            revision: Some(1),
            token: 0,
            input,
        }
    }

    fn move_to(x: i32) -> Request {
        input(Input::Move {
            point: Point { x, y: 0 },
        })
    }

    fn down() -> Request {
        input(Input::Down {
            point: Point { x: 0, y: 0 },
        })
    }

    fn drain(q: &Inbox) -> Vec<(Stamp, Request)> {
        std::iter::from_fn(|| q.recv_timeout(Duration::ZERO).ok()).collect()
    }

    // The x coordinate of each move and a name for everything else.
    fn order(q: &Inbox) -> Vec<String> {
        drain(q)
            .into_iter()
            .map(|(_, request)| match request {
                Request::Input { input, .. } => match input {
                    Input::Move { point } => point.x.to_string(),
                    Input::Down { .. } => "down".into(),
                    Input::Up => "up".into(),
                    Input::Leave => "leave".into(),
                    Input::Wheel { .. } => "wheel".into(),
                    Input::Key { .. } => "key".into(),
                    _ => "input".into(),
                },
                _ => "other".into(),
            })
            .collect()
    }

    #[test]
    fn only_adjacent_moves_merge_and_everything_else_keeps_its_order() {
        let q = Inbox::default();
        let key = || {
            input(Input::Key {
                code: "KeyA".into(),
                shift: false,
                alt: None,
            })
        };
        let wheel = input(Input::Wheel {
            point: Point { x: 0, y: 0 },
            down: true,
        });
        for request in [
            move_to(1),
            move_to(2),
            down(),
            move_to(3),
            move_to(4),
            move_to(5),
            input(Input::Up),
            input(Input::Up),
            move_to(6),
            input(Input::Leave),
            move_to(7),
            key(),
            key(),
            move_to(8),
            wheel,
            move_to(9),
            Request::Volume {
                stream: 1,
                percent: 5,
            },
            move_to(10),
            move_to(11),
        ] {
            q.send(Stamp::default(), request).unwrap();
        }
        assert_eq!(
            order(&q),
            [
                "2", "down", "5", "up", "up", "6", "leave", "7", "key", "key", "8", "wheel", "9",
                "other", "11"
            ]
        );
    }

    #[test]
    fn moves_from_different_contexts_never_merge() {
        let gate = Gate::default();
        let q = Inbox::default();
        let send = |revision, token, x| {
            let point = Point { x, y: 0 };
            q.send(
                gate.stamp(),
                Request::Input {
                    revision,
                    token,
                    input: Input::Move { point },
                },
            )
            .unwrap();
        };
        send(Some(1), 0, 1);
        send(Some(2), 0, 2);
        send(None, 0, 3);
        send(None, 1, 4);
        for (x, change) in [
            (5, Gate::blur as fn(&Gate)),
            (6, Gate::pause),
            (7, Gate::revoke),
        ] {
            change(&gate);
            send(None, 1, x);
        }
        assert_eq!(order(&q), ["1", "2", "3", "4", "5", "6", "7"]);
    }

    #[test]
    fn moves_never_revoke_control_or_displace_a_press_and_release() {
        let q = Inbox::default();
        let send = |r| q.send(Stamp::default(), r);
        for x in 0..CAPACITY as i32 {
            send(move_to(x)).unwrap();
            send(if x % 2 == 0 { down() } else { input(Input::Up) }).unwrap();
        }
        // The final position of a drag survives, but a release that does not
        // fit must stop control instead of disappearing.
        for x in 100..200 {
            send(move_to(x)).unwrap();
        }
        assert!(send(input(Input::Up)).is_err());
        assert!(send(down()).is_err());
        let order = order(&q);
        assert_eq!(order.len(), CAPACITY + MOVES);
        assert_eq!(order.last().unwrap(), "199");
        assert_eq!(
            order
                .iter()
                .filter(|r| ["down", "up"].contains(&&***r))
                .count(),
            CAPACITY
        );
    }

    #[test]
    fn outdated_moves_are_bounded_and_do_not_block_other_requests() {
        let gate = Gate::default();
        let q = Inbox::default();
        for x in 0..100 {
            gate.blur();
            q.send(gate.stamp(), move_to(x)).unwrap();
        }
        q.send(gate.stamp(), down()).unwrap();
        q.send(gate.stamp(), input(Input::Up)).unwrap();
        assert_eq!(drain(&q).len(), MOVES + 2);
    }

    #[test]
    fn disable_and_stop_discard_pending_moves() {
        for stop in [Request::Disable, Request::StopReceiver] {
            let q = Inbox::default();
            for request in [Request::Forget, move_to(1), down(), move_to(2), stop] {
                q.send(Stamp::default(), request).unwrap();
            }
            assert_eq!(order(&q), ["other", "other"]);
        }
    }

    const PICTURE: Rect = Rect {
        x: 0,
        y: 0,
        width: 401,
        height: 801,
    };

    /// A link on a virtual clock. The user keeps hovering while the worker is
    /// busy, and a rejected request revokes control like Controller::dispatch.
    struct Hovering<'a> {
        inbox: &'a Inbox,
        gate: Gate,
        now: Cell<Instant>,
        next: Cell<Instant>,
        moves: Cell<i32>,
        keys: RefCell<Vec<u8>>,
    }

    impl Hovering<'_> {
        fn advance(&self, time: Duration) {
            self.now.set(self.now.get() + time);
            while self.next.get() <= self.now.get() {
                self.next.set(self.next.get() + Duration::from_millis(30));
                self.moves.set(self.moves.get() + 1);
                let request = move_to(self.moves.get());
                if self.inbox.send(self.gate.stamp(), request).is_err() {
                    self.gate.revoke();
                }
            }
        }
    }

    impl Output for Hovering<'_> {
        fn now(&self) -> Instant {
            self.now.get()
        }
        fn wait_until(&self, deadline: Instant) {
            self.advance(deadline.saturating_duration_since(self.now.get()));
        }
        fn send(&self, report: Report, bytes: &[u8], release: bool) -> Result<(), SendError> {
            assert_eq!(report, Report::Keyboard);
            if !self.gate.allows(Stamp::default(), true, release) {
                return Err(SendError::Interrupted);
            }
            if !release {
                self.keys.borrow_mut().push(bytes[2]);
            }
            Ok(())
        }
    }

    #[test]
    fn hovering_while_an_agent_types_keeps_control_and_every_key() {
        let inbox = Inbox::default();
        let start = Instant::now();
        let link = Hovering {
            inbox: &inbox,
            gate: Gate::default(),
            now: Cell::new(start),
            next: Cell::new(start),
            moves: Cell::new(0),
            keys: RefCell::default(),
        };
        let mut settings = Settings::for_view(false);
        settings.mode = Mode::Precise;
        let mut session = Session::new(Stamp::default(), settings, PICTURE);
        let display = Display {
            key: String::new(),
            view: crate::approval::View::Portrait,
            width: 401,
            height: 801,
            revision: 1,
        };
        let steps = Call::TypeText {
            text: "a".repeat(128),
        }
        .plan(&display, PICTURE, &session, [true; 5])
        .unwrap();
        execute(steps, &mut session, &link).unwrap();
        assert_eq!(*link.keys.borrow(), [4; 128]);
        assert!(link.moves.get() > CAPACITY as i32);
        assert_eq!(link.gate.stamp(), Stamp::default());
        // The next click still fits, after the latest hover position.
        inbox.send(Stamp::default(), down()).unwrap();
        inbox.send(Stamp::default(), input(Input::Up)).unwrap();
        assert_eq!(
            order(&inbox),
            [link.moves.get().to_string().as_str(), "down", "up"]
        );
    }

    #[test]
    fn a_slow_drag_in_pointer_mode_keeps_all_motion_and_releases_last() {
        #[derive(Default)]
        struct Motion(Cell<i32>, RefCell<Vec<u8>>);
        impl Output for Motion {
            fn wait(&self, _: u64) {}
            fn send(&self, report: Report, bytes: &[u8], _: bool) -> Result<(), SendError> {
                assert_eq!(report, Report::Mouse);
                self.0.set(self.0.get() + i32::from(bytes[1] as i8));
                self.1.borrow_mut().push(bytes[0]);
                Ok(())
            }
        }
        let q = Inbox::default();
        let mut settings = Settings::for_view(false);
        settings.mode = Mode::Pointer;
        let mut session = Session::new(Stamp::default(), settings, PICTURE);
        let out = Motion::default();
        q.send(Stamp::default(), down()).unwrap();
        // The link handles one request while the mouse reports twenty moves.
        for x in 1..=400 {
            q.send(Stamp::default(), move_to(x)).unwrap();
            if x % 20 == 0
                && let Ok((_, Request::Input { input, .. })) = q.recv_timeout(Duration::ZERO)
            {
                session.handle(input, &out).unwrap();
            }
        }
        q.send(Stamp::default(), input(Input::Up)).unwrap();
        for (_, request) in drain(&q) {
            if let Request::Input { input, .. } = request {
                session.handle(input, &out).unwrap();
            }
        }
        assert_eq!(out.0.get(), 400);
        let buttons = out.1.borrow();
        assert_eq!(buttons.iter().filter(|b| **b == 0).count(), 1);
        assert_eq!(buttons.last(), Some(&0));
    }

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
