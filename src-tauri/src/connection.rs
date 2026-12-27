#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Connection {
    Idle,
    Live,
    Recovering,
}

impl Connection {
    pub fn from_status(attached: bool, recovering: bool) -> Self {
        if attached {
            Self::Live
        } else if recovering {
            Self::Recovering
        } else {
            Self::Idle
        }
    }

    pub fn message(self, next: Self) -> Option<&'static str> {
        use Connection::*;
        match (self, next) {
            (Idle, Live) => Some("Screen mirroring started."),
            (Live, Recovering) => Some("Mirroring stopped. Reconnecting…"),
            (Live, Idle) => Some("Screen mirroring ended."),
            (Recovering, Live) => Some("Screen mirroring resumed."),
            (Recovering, Idle) => Some("Could not reconnect. Open Nearside to try again."),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Connection::*;
    #[test]
    fn only_mirror_transitions_generate_messages() {
        for phase in [Idle, Live, Recovering] {
            assert_eq!(phase.message(phase), None);
        }
        assert_eq!(Idle.message(Recovering), None);
        assert!(Live.message(Recovering).is_some());
        assert_ne!(Recovering.message(Live), Idle.message(Live));
        assert!(Recovering.message(Idle).is_some());
    }
}
