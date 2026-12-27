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
    deadline: Option<Instant>,
    next: Instant,
    attempts: usize,
    pub bluetooth: bool,
}

impl Recovery {
    pub fn new(now: Instant, bluetooth: bool) -> Self {
        Self {
            deadline: Some(now + Duration::from_secs(90)),
            next: now + Duration::from_secs(2),
            attempts: 0,
            bluetooth,
        }
    }
    pub fn standby(now: Instant) -> Self {
        Self {
            deadline: None,
            next: now,
            attempts: 0,
            bluetooth: false,
        }
    }

    pub fn is_standby(&self) -> bool {
        self.deadline.is_none()
    }

    pub fn tick(&mut self, now: Instant, listening: bool, online: bool) -> Action {
        if self.deadline.is_some_and(|end| now >= end) {
            return Action::Expire;
        }
        if listening || now < self.next || !online {
            return Action::Wait;
        }
        let delay = match [3, 6, 12].get(self.attempts) {
            Some(delay) => *delay,
            None if self.is_standby() => 60,
            None => return Action::Expire,
        };
        self.next = now + Duration::from_secs(delay);
        self.attempts += 1;
        Action::Start
    }
}

// An extra adapter (e.g. a VPN) need not interrupt a live stream.
#[derive(Default)]
pub struct Addresses(Vec<std::net::Ipv4Addr>);
impl Addresses {
    pub fn replaced(&mut self, next: Vec<std::net::Ipv4Addr>) -> bool {
        let changed = !self.0.is_empty() && !self.0.iter().any(|ip| next.contains(ip));
        self.0 = next;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moving_between_networks_invalidates_bindings_once() {
        let mut a = Addresses::default();
        let wired = [192, 168, 0, 1].into();
        let vpn = [10, 0, 0, 1].into();
        assert!(!a.replaced(vec![wired]));
        assert!(!a.replaced(vec![wired, vpn]));
        assert!(!a.replaced(vec![wired]));
        assert!(a.replaced(vec![vpn]));
        assert!(!a.replaced(vec![vpn]));
        assert!(a.replaced(vec![]));
        assert!(!a.replaced(vec![]));
    }

    #[test]
    fn standby_waits_without_bluetooth_and_backs_off_until_cancelled() {
        let start = Instant::now();
        let mut r = Recovery::standby(start);
        assert!(r.is_standby() && !r.bluetooth);
        assert_eq!(r.tick(start, false, false), Action::Wait);
        for at in [0, 3, 9, 21, 81, 141] {
            let time = start + Duration::from_secs(at);
            assert_eq!(r.tick(time, true, true), Action::Wait);
            assert_eq!(r.tick(time, false, true), Action::Start);
            assert_eq!(r.tick(time, false, true), Action::Wait);
        }
    }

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
