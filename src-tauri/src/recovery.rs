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

// Track the addresses present at launch. A VPN that stays up must not mask
// loss of a LAN address. Adding a VPN need not interrupt an active picture.
#[derive(Default)]
pub struct Addresses(Option<Vec<std::net::Ipv4Addr>>);

impl Addresses {
    pub fn reset(&mut self, baseline: Option<Vec<std::net::Ipv4Addr>>) {
        self.0 = baseline;
    }

    pub fn replaced(&mut self, next: Vec<std::net::Ipv4Addr>, live: bool) -> bool {
        let Some(bound) = &self.0 else {
            self.0 = Some(next);
            return false;
        };
        let lost = bound.iter().any(|ip| !next.contains(ip));
        let added = !live && next.iter().any(|ip| !bound.contains(ip));
        if lost || added {
            self.0 = Some(next);
        }
        lost || added
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persistent_vpn_does_not_hide_a_lan_switch() {
        let mut a = Addresses::default();
        let wired = [192, 168, 0, 1].into();
        let wifi = [192, 168, 1, 1].into();
        let vpn = [10, 0, 0, 1].into();
        assert!(!a.replaced(vec![wired, vpn], true));
        assert!(!a.replaced(vec![vpn, wired], true));
        assert!(a.replaced(vec![wifi, vpn], true));
        assert!(!a.replaced(vec![vpn, wifi], true));
    }

    #[test]
    fn moving_between_networks_invalidates_bindings_once() {
        let mut a = Addresses::default();
        let wired = [192, 168, 0, 1].into();
        let vpn = [10, 0, 0, 1].into();
        assert!(!a.replaced(vec![wired], true));
        assert!(!a.replaced(vec![wired, vpn], true));
        assert!(!a.replaced(vec![wired], true));
        assert!(a.replaced(vec![vpn], true));
        assert!(!a.replaced(vec![vpn], true));
        assert!(a.replaced(vec![], true));
        assert!(!a.replaced(vec![], true));
    }

    #[test]
    fn a_listener_started_during_a_network_gap_rebinds_when_wifi_arrives() {
        let mut a = Addresses::default();
        let vpn = [10, 0, 0, 1].into();
        let wifi = [192, 168, 1, 1].into();
        a.reset(Some(vec![vpn]));
        assert!(a.replaced(vec![vpn, wifi], false));
        a.reset(Some(vec![vpn, wifi]));
        assert!(!a.replaced(vec![wifi, vpn], false));
        assert!(a.replaced(vec![vpn], false));
        a.reset(None);
        assert!(!a.replaced(vec![wifi], true));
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
