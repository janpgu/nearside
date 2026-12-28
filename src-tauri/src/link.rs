//! What the Bluetooth service reports about the phone, and what a change of
//! that report means for an active control session.
use crate::reports::{Report, Subscriptions};

#[derive(Default)]
pub struct Discovery {
    pub device: Option<String>,
    pub ambiguous: bool,
    pub message: String,
    pub revision: Option<u64>,
    pub available: Subscriptions,
}

impl Discovery {
    /// Control never continues on a link that differs from the approved one.
    /// The status text alone does not count.
    pub fn changed(&self, next: &Self) -> bool {
        next.revision != self.revision
            || next.available != self.available
            || next.device != self.device
            || next.ambiguous != self.ambiguous
    }

    /// Saved control must not resume by itself for another phone or for more
    /// than one. The first phone to appear is not a replacement.
    pub fn replaced(&self, next: &Self) -> bool {
        next.ambiguous || (self.device.is_some() && self.device != next.device)
    }

    /// The reports the interface may offer.
    pub fn subscriptions(&self) -> Subscriptions {
        if self.revision.is_some() {
            self.available
        } else {
            [false; Report::ALL.len()]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paired(device: &str) -> Discovery {
        Discovery {
            device: Some(device.into()),
            revision: Some(1),
            available: [true; 5],
            ..Default::default()
        }
    }

    #[test]
    fn any_difference_except_the_message_ends_the_session() {
        let phone = paired("a");
        assert!(!phone.changed(&Discovery {
            message: "Paired with iPhone".into(),
            ..paired("a")
        }));
        for next in [
            paired("b"),
            Discovery {
                revision: Some(2),
                ..paired("a")
            },
            Discovery {
                available: [true, true, true, false, true],
                ..paired("a")
            },
            Discovery {
                ambiguous: true,
                ..paired("a")
            },
            Discovery::default(),
        ] {
            assert!(phone.changed(&next));
        }
    }

    #[test]
    fn only_another_or_an_ambiguous_phone_cancels_automatic_restore() {
        let ambiguous = Discovery {
            ambiguous: true,
            ..Default::default()
        };
        assert!(!Discovery::default().replaced(&paired("a")));
        assert!(!paired("a").replaced(&paired("a")));
        assert!(paired("a").replaced(&paired("b")));
        assert!(paired("a").replaced(&Discovery::default()));
        assert!(Discovery::default().replaced(&ambiguous));
    }

    #[test]
    fn reports_are_offered_only_on_a_confirmed_link() {
        assert_eq!(paired("a").subscriptions(), [true; 5]);
        let unconfirmed = Discovery {
            revision: None,
            ..paired("a")
        };
        assert_eq!(unconfirmed.subscriptions(), [false; 5]);
    }
}
