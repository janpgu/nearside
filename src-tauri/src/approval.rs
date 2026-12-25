use crate::{
    geometry::Orientation,
    input::{Mode, Settings},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs, io,
    path::PathBuf,
    time::{Duration, Instant},
};

// View selection affects calibration only. It never establishes identity.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum View {
    Portrait,
    Landscape,
    InnerPortrait,
    InnerLandscape,
}

impl View {
    pub fn new(inner: bool, landscape: bool) -> Self {
        match (inner, landscape) {
            (false, false) => Self::Portrait,
            (false, true) => Self::Landscape,
            (true, false) => Self::InnerPortrait,
            (true, true) => Self::InnerLandscape,
        }
    }

    pub fn defaults(self) -> Settings {
        Settings::for_view(matches!(self, Self::Landscape | Self::InnerLandscape))
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Approval {
    target: [u8; 32],
    pointer: bool,
    views: BTreeMap<View, Settings>,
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
        Self::decode(&fs::read(path().ok()?).ok()?)
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        #[derive(Deserialize)]
        struct Legacy {
            target: [u8; 32],
            settings: Settings,
        }
        if let Ok(approval) = serde_json::from_slice(bytes) {
            return Some(approval);
        }
        let old: Legacy = serde_json::from_slice(bytes).ok()?;
        let wide = matches!(
            old.settings.orientation,
            Orientation::TopLeft | Orientation::TopRight
        );
        Some(Self::updated(
            None,
            old.target,
            View::new(false, wide),
            old.settings,
        ))
    }

    pub fn settings(&self, view: View) -> Settings {
        if let Some(saved) = self.views.get(&view) {
            return *saved;
        }
        // An absolute mouse follows the displayed frame in all orientations.
        // Keep explicit calibrations and the fallback of pre-Precise approvals.
        if self.views.values().any(|entry| entry.mode == Mode::Precise) {
            return Settings {
                mode: Mode::Precise,
                ..Settings::for_view(false)
            };
        }
        Settings {
            mode: if self.pointer {
                Mode::Pointer
            } else {
                Mode::Touch
            },
            ..view.defaults()
        }
    }

    pub fn updated(
        previous: Option<&Self>,
        target: [u8; 32],
        view: View,
        settings: Settings,
    ) -> Self {
        let mut next = previous
            .filter(|p| p.target == target)
            .cloned()
            .unwrap_or_else(|| Self {
                target,
                pointer: settings.mode == Mode::Pointer,
                views: BTreeMap::new(),
            });
        next.views.insert(view, settings);
        next
    }

    pub fn save(&self) -> io::Result<()> {
        fs::write(path()?, serde_json::to_vec(self)?)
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
    fn migrates_the_old_permission_and_keeps_each_mapping_separate() {
        let old = serde_json::json!({"target":vec![1u8;32], "settings":{"orientation":"portrait","ratio":"wide","pointer":false}});
        let saved = Approval::decode(&serde_json::to_vec(&old).unwrap()).unwrap();
        assert!(saved.matches(Some([1; 32])));
        assert_eq!(saved.settings(View::Portrait).ratio, Ratio::Wide);
        assert_eq!(saved.settings(View::Landscape), Settings::for_view(true));
        let mut rotated = saved.settings(View::Landscape);
        rotated.reverse();
        let next = Approval::updated(Some(&saved), [1; 32], View::Landscape, rotated);
        let next = Approval::decode(&serde_json::to_vec(&next).unwrap()).unwrap();
        assert_eq!(
            next.settings(View::Landscape).orientation,
            Orientation::TopLeft
        );
        assert_eq!(
            next.settings(View::Portrait),
            saved.settings(View::Portrait)
        );
        let inner = Settings {
            mode: Mode::Pointer,
            ..Settings::for_view(false)
        };
        let next = Approval::updated(Some(&next), [1; 32], View::InnerPortrait, inner);
        assert_eq!(next.settings(View::InnerPortrait), inner);
        assert_eq!(
            next.settings(View::Portrait),
            saved.settings(View::Portrait)
        );
        assert_eq!(
            next.settings(View::InnerLandscape),
            Settings::for_view(true)
        );
        let other = Approval::updated(Some(&next), [2; 32], View::Landscape, rotated);
        assert_eq!(other.settings(View::Portrait), Settings::for_view(false));
    }

    #[test]
    fn precise_follows_a_fold_without_overwriting_saved_calibration() {
        let precise = Settings {
            mode: Mode::Precise,
            ..Settings::for_view(false)
        };
        let approved = Approval::updated(None, [1; 32], View::Portrait, precise);
        for view in [
            View::Portrait,
            View::Landscape,
            View::InnerPortrait,
            View::InnerLandscape,
        ] {
            assert_eq!(approved.settings(view), precise);
        }
        let custom = Settings::for_view(true);
        let approved = Approval::updated(Some(&approved), [1; 32], View::InnerLandscape, custom);
        let approved = Approval::updated(Some(&approved), [1; 32], View::InnerPortrait, precise);
        assert_eq!(approved.settings(View::InnerLandscape), custom);
        assert_eq!(approved.settings(View::Portrait), precise);
    }

    #[test]
    fn upgrading_to_precise_keeps_legacy_outer_settings_and_independent_inner_rotations() {
        let old = serde_json::json!({
            "target":vec![1u8;32], "pointer":false,
            "views":{
                "portrait":{"orientation":"portrait","ratio":"tall","pointer":false},
                "innerLandscape":{"orientation":"topRight","ratio":"full","pointer":true}
            }
        });
        let saved = Approval::decode(&serde_json::to_vec(&old).unwrap()).unwrap();
        assert_eq!(saved.settings(View::InnerLandscape).mode, Mode::Pointer);
        let mut precise = Settings {
            mode: Mode::Precise,
            ..Settings::for_view(false)
        };
        let next = Approval::updated(Some(&saved), [1; 32], View::InnerLandscape, precise);
        assert_eq!(next.settings(View::InnerPortrait), precise);
        precise.reverse();
        let next = Approval::updated(Some(&next), [1; 32], View::InnerPortrait, precise);
        let next = Approval::decode(&serde_json::to_vec(&next).unwrap()).unwrap();
        assert_eq!(next.settings(View::InnerPortrait), precise);
        assert_eq!(
            next.settings(View::InnerLandscape).orientation,
            Orientation::Portrait
        );
        assert_eq!(next.settings(View::InnerLandscape).mode, Mode::Precise);
        assert_eq!(next.settings(View::Portrait).mode, Mode::Touch);
        assert_eq!(next.settings(View::Portrait).ratio, Ratio::Tall);
        assert_eq!(next.settings(View::Landscape).mode, Mode::Precise);
        assert_eq!(
            next.settings(View::Landscape).orientation,
            Orientation::Portrait
        );
    }

    #[test]
    fn approval_requires_both_identities_and_never_stores_the_device_name() {
        let approval = Approval::updated(
            None,
            target(&[1; 32], "paired-id"),
            View::Portrait,
            Settings {
                orientation: Orientation::Portrait,
                ratio: Ratio::Full,
                mode: Mode::Touch,
            },
        );
        let json = serde_json::to_string(&approval).unwrap();
        assert!(!json.contains("paired-id"));
        let saved: Approval = serde_json::from_str(&json).unwrap();
        assert!(saved.matches(Some(target(&[1; 32], "paired-id"))));
        assert!(!saved.matches(None));
        assert!(!saved.matches(Some(target(&[2; 32], "paired-id"))));
        assert!(!saved.matches(Some(target(&[1; 32], "other"))));
    }
}
