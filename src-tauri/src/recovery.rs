//! A dropped live mirror may briefly reopen the receiver. An explicit stop
//! always cancels this window, including during network outages and backoff.
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq)]
pub enum Action {
    Wait,
    Start,
    Expire,
}

#[derive(Debug)]
pub struct Recovery {
    deadline: Instant,
    next: Instant,
    attempts: usize,
    pub bluetooth: bool,
}

impl Recovery {
    pub fn new(now: Instant, bluetooth: bool) -> Self {
        Self {
            deadline: now + Duration::from_secs(90),
            next: now + Duration::from_secs(2),
            attempts: 0,
            bluetooth,
        }
    }
    pub fn tick(&mut self, now: Instant, listening: bool, online: bool) -> Action {
        if now >= self.deadline {
            return Action::Expire;
        }
        if listening || now < self.next || !online {
            return Action::Wait;
        }
        let Some(delay) = [3, 6, 12].get(self.attempts) else {
            return Action::Expire;
        };
        self.next = now + Duration::from_secs(*delay);
        self.attempts += 1;
        Action::Start
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn outages_do_not_consume_attempts_and_waiting_for_a_phone_expires() {
        let now = Instant::now();
        let mut r = Recovery::new(now, false);
        assert!(!r.bluetooth);
        let after = |s| now + Duration::from_secs(s);
        assert_eq!(r.tick(now, false, true), Action::Wait);
        assert_eq!(r.tick(after(15), false, false), Action::Wait);
        assert_eq!(r.tick(after(16), false, true), Action::Start);
        assert_eq!(r.tick(after(70), true, true), Action::Wait);
        assert_eq!(r.tick(after(90), true, true), Action::Expire);
    }
    #[test]
    fn failed_restarts_are_bounded() {
        let now = Instant::now();
        let mut r = Recovery::new(now, true);
        let mut tick = |s| r.tick(now + Duration::from_secs(s), false, true);
        assert_eq!(tick(2), Action::Start);
        assert_eq!(tick(4), Action::Wait);
        assert_eq!(tick(5), Action::Start);
        assert_eq!(tick(11), Action::Start);
        assert_eq!(tick(23), Action::Expire);
    }
}
