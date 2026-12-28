//! Own the receiver and its mirror together. Only a decoded picture ends a
//! retry window. A child that exits before that must not reset its budget.
use crate::{
    recovery::{Action, Recovery},
    runtime::ReceiverProcess,
};
use std::time::Instant;

#[derive(Default)]
pub enum Listener<M> {
    #[default]
    Stopped,
    Waiting(Recovery),
    Listening(ReceiverProcess, Option<Recovery>),
    Live(ReceiverProcess, M),
}

#[derive(Clone, Copy)]
pub enum End {
    Stop,
    NetworkChanged,
    StreamLost,
}

impl<M> Listener<M> {
    pub fn process(&self) -> Option<&ReceiverProcess> {
        match self {
            Self::Listening(process, _) | Self::Live(process, _) => Some(process),
            _ => None,
        }
    }

    pub fn mirror(&self) -> Option<&M> {
        match self {
            Self::Live(_, mirror) => Some(mirror),
            _ => None,
        }
    }

    pub fn recovery(&self) -> Option<&Recovery> {
        match self {
            Self::Waiting(plan) | Self::Listening(_, Some(plan)) => Some(plan),
            _ => None,
        }
    }

    pub fn recovery_mut(&mut self) -> Option<&mut Recovery> {
        match self {
            Self::Waiting(plan) | Self::Listening(_, Some(plan)) => Some(plan),
            _ => None,
        }
    }

    pub fn tick(&mut self, now: Instant, online: bool) -> Action {
        let listening = self.process().is_some();
        self.recovery_mut()
            .map_or(Action::Wait, |plan| plan.tick(now, listening, online))
    }

    pub fn started(&mut self, process: ReceiverProcess) -> Result<(), String> {
        let retry = match std::mem::take(self) {
            Self::Stopped => None,
            Self::Waiting(plan) => Some(plan),
            other => {
                *self = other;
                return Err("Receiver already running.".into());
            }
        };
        *self = Self::Listening(process, retry);
        Ok(())
    }

    pub fn picture(&mut self, mirror: M) {
        match std::mem::take(self) {
            Self::Listening(process, _) | Self::Live(process, _) => {
                *self = Self::Live(process, mirror)
            }
            other => *self = other,
        }
    }

    pub fn end(&mut self, reason: End, policy: impl FnOnce() -> Option<Recovery>) {
        let previous = std::mem::take(self);
        if matches!(reason, End::Stop) {
            return;
        }
        let plan = match previous {
            Self::Stopped => None,
            Self::Waiting(plan) | Self::Listening(_, Some(plan)) => Some(plan),
            // Don't repeatedly restart a manual launch that never produced video.
            Self::Listening(_, None) if matches!(reason, End::StreamLost) => {
                policy().filter(Recovery::is_standby)
            }
            _ => policy(),
        };
        *self = plan.map_or(Self::Stopped, Self::Waiting);
    }
}
