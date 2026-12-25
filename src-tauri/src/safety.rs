use std::sync::atomic::{AtomicU64, Ordering::SeqCst};

// Native focus events can revoke permission while the Bluetooth worker is blocked.
#[derive(Default)]
pub struct Gate(AtomicU64);

impl Gate {
    pub fn epoch(&self) -> u64 {
        self.0.load(SeqCst)
    }
    pub fn revoke(&self) {
        self.0.fetch_add(1, SeqCst);
    }
    pub fn allows(&self, epoch: u64, focused: bool, release: bool) -> bool {
        release || (self.epoch() == epoch && focused)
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
        let epoch = gate.epoch();
        assert!(gate.allows(epoch, true, false));
        assert!(!gate.allows(epoch, false, false));
        gate.revoke();
        assert!(!gate.allows(epoch, true, false));
        assert!(gate.allows(epoch, false, true));
    }

    #[test]
    fn duplicate_reports_are_ok_but_new_subscribers_are_not() {
        assert!(single_target(&1, [1, 1, 1].iter()));
        assert!(!single_target(&1, [1, 2].iter()));
        assert!(!single_target(&1, [2].iter()));
        assert!(!single_target(&1, [].iter()));
    }
}
