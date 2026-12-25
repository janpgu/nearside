use crate::input::Settings;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize)]
pub struct Approval {
    target: [u8; 32],
    pub settings: Settings,
}

pub fn target(sender: &[u8; 32], bluetooth: &str) -> [u8; 32] {
    Sha256::new()
        .chain_update(sender)
        .chain_update(bluetooth.as_bytes())
        .finalize()
        .into()
}

fn path() -> io::Result<PathBuf> {
    let dir = std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?;
    Ok(PathBuf::from(dir).join("Nearside").join("control.json"))
}

impl Approval {
    pub fn load() -> Option<Self> {
        serde_json::from_slice(&fs::read(path().ok()?).ok()?).ok()
    }
    pub fn save(target: [u8; 32], settings: Settings) -> io::Result<Self> {
        let approval = Self { target, settings };
        fs::write(path()?, serde_json::to_vec(&approval)?)?;
        Ok(approval)
    }
    pub fn forget() -> io::Result<()> {
        match fs::remove_file(path()?) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }

    pub fn matches(&self, pair: Option<[u8; 32]>) -> bool {
        pair == Some(self.target)
    }
}

// One opportunity per explicit Connect. The first picture changes the layout
// and Windows delivers HID subscriptions separately during setup.
#[derive(Default)]
pub struct Restore(Option<Instant>);

impl Restore {
    pub fn begin(now: Instant) -> Self {
        Self(Some(now))
    }

    pub fn cancel(&mut self) {
        self.0 = None;
    }

    pub fn changed(&mut self, now: Instant) {
        if self.0.is_some() {
            self.0 = Some(now);
        }
    }

    pub fn take_if_ready(&mut self, now: Instant) -> bool {
        if self
            .0
            .is_some_and(|since| now.saturating_duration_since(since) >= Duration::from_millis(500))
        {
            self.cancel();
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Orientation, Ratio};
    #[test]
    fn restoration_waits_for_stable_layout_and_subscriptions_and_runs_once() {
        let start = Instant::now();
        let mut restore = Restore::begin(start);
        restore.changed(start + Duration::from_millis(400));
        assert!(!restore.take_if_ready(start + Duration::from_millis(800)));
        assert!(restore.take_if_ready(start + Duration::from_secs(1)));
        restore.changed(start + Duration::from_secs(2));
        assert!(!restore.take_if_ready(start + Duration::from_secs(3)));
    }

    #[test]
    fn cancelling_during_setup_prevents_late_auto_enable() {
        let start = Instant::now();
        let mut restore = Restore::begin(start);
        restore.cancel();
        restore.changed(start);
        assert!(!restore.take_if_ready(start + Duration::from_secs(2)));
    }

    #[test]
    fn approval_requires_both_identities_and_never_stores_the_device_name() {
        let approval = Approval {
            target: target(&[1; 32], "paired-id"),
            settings: Settings {
                orientation: Orientation::Portrait,
                ratio: Ratio::Full,
                pointer: false,
            },
        };
        let json = serde_json::to_string(&approval).unwrap();
        assert!(!json.contains("paired-id"));
        let saved: Approval = serde_json::from_str(&json).unwrap();
        assert!(saved.matches(Some(target(&[1; 32], "paired-id"))));
        assert!(!saved.matches(None));
        assert!(!saved.matches(Some(target(&[2; 32], "paired-id"))));
        assert!(!saved.matches(Some(target(&[1; 32], "other"))));
    }
}
