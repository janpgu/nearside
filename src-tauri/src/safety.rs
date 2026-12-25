use std::sync::atomic::{AtomicU64, Ordering::SeqCst};

// A token lasts until explicit disarm. Each blur invalidates only work from
// the previous focus period, even if the worker is still sending a gesture.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Stamp {
    pub token: u64,
    pub focus: u64,
}

#[derive(Default)]
pub struct Gate {
    token: AtomicU64,
    focus: AtomicU64,
}

impl Gate {
    pub fn stamp(&self) -> Stamp {
        Stamp {
            token: self.token.load(SeqCst),
            focus: self.focus.load(SeqCst),
        }
    }
    pub fn pause(&self) {
        self.focus.fetch_add(1, SeqCst);
    }
    pub fn revoke(&self) {
        self.token.fetch_add(1, SeqCst);
    }
    pub fn allows(&self, stamp: Stamp, focused: bool, release: bool) -> bool {
        release || (self.stamp() == stamp && focused)
    }
}

pub fn single_target<'a, T: PartialEq + 'a>(
    expected: &T,
    subscribers: impl Iterator<Item = &'a T>,
) -> bool {
    let mut found = false;
    for id in subscribers {
        if id != expected {
            return false;
        }
        found = true;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn focus_loss_cancels_queued_input_even_after_refocus() {
        let gate = Gate::default();
        let before = gate.stamp();
        assert!(gate.allows(before, true, false));
        assert!(!gate.allows(before, false, false));
        gate.pause();
        let first_click = gate.stamp();
        assert_eq!(first_click.token, before.token);
        assert!(gate.allows(first_click, true, false));
        assert!(!gate.allows(first_click, false, false));
        assert!(!gate.allows(before, true, false));
        assert!(gate.allows(before, false, true));
    }

    #[test]
    fn focus_cannot_restore_revoked_permission() {
        let gate = Gate::default();
        let before = gate.stamp();
        gate.pause();
        gate.revoke();
        gate.pause();
        assert_ne!(before.token, gate.stamp().token);
        assert!(!gate.allows(before, true, false));
    }

    #[test]
    fn duplicate_reports_are_ok_but_new_subscribers_are_not() {
        assert!(single_target(&1, [1, 1, 1].iter()));
        assert!(!single_target(&1, [1, 2].iter()));
        assert!(!single_target(&1, [2].iter()));
        assert!(!single_target(&1, [].iter()));
    }
}
