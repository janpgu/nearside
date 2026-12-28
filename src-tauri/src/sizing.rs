use crate::geometry::Rect;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// Keep manual placement separate from automatic resizes. A temporary work-area
// clamp or a fold must not replace the scale chosen by dragging the window.
#[derive(Default, Deserialize, Serialize)]
pub struct Placement {
    pub home: Option<Rect>,
    pub mirror: Option<Rect>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    scales: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    zoom: Option<f64>,
}

impl Placement {
    pub fn decode(bytes: &[u8]) -> Self {
        let mut saved: Self = serde_json::from_slice(bytes).unwrap_or_default();
        let valid = |r: &Rect| {
            r.x.unsigned_abs() <= 100_000
                && r.y.unsigned_abs() <= 100_000
                && (220..=32768).contains(&r.width)
                && (320..=32768).contains(&r.height)
        };
        saved.home = saved.home.filter(valid);
        saved.mirror = saved.mirror.filter(valid);
        let valid_scale = |z: &f64| (0.01..=100.0).contains(z);
        saved.zoom = saved.zoom.filter(valid_scale);
        saved.scales.retain(|key, z| {
            key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit()) && valid_scale(z)
        });
        saved
    }

    pub fn remember_scale(&mut self, device: &str, scale: f64) {
        self.scales.insert(device.to_owned(), scale);
    }

    // Only the first normal mirror inherits a pre-profile window scale.
    pub fn scale(&mut self, device: &str, reset: bool) -> (f64, bool) {
        let legacy = self.zoom.take();
        if let Some(scale) = legacy {
            self.scales.entry(device.to_owned()).or_insert(scale);
        }
        let removed = reset && self.scales.remove(device).is_some();
        let scale = self.scales.get(device).copied().unwrap_or(1.0);
        (scale, removed || legacy.is_some())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Frame {
    pub width: i32,
    pub height: i32,
    pub controls: i32,
    #[serde(default)]
    pub floating: bool,
    pub diagonal: Option<f64>,
}

impl Frame {
    pub fn valid(self) -> bool {
        (2..=8192).contains(&self.width)
            && (2..=8192).contains(&self.height)
            && (0..=2048).contains(&self.controls)
            && self.diagonal.is_none_or(|d| (1.0..=20000.0).contains(&d))
    }
}

// All lengths here are physical pixels. The frame excludes controls and
// non-client borders, so the video and the outer window have different ratios.
pub struct Sizing {
    pub frame: Frame,
    pub borders: (i32, i32),
    pub minimum_client: (i32, i32),
    pub work: Rect,
}

impl Sizing {
    fn size(&self, scale: f64) -> (i32, i32) {
        let (w, h) = (self.frame.width as f64, self.frame.height as f64);
        let (dx, dy) = (self.borders.0, self.borders.1 + self.frame.controls);
        let (min_w, min_h) = self.minimum_client;
        let max_scale = ((self.work.width - dx) as f64 / w).min((self.work.height - dy) as f64 / h);
        let min_scale = (min_w as f64 / w).min((min_h - self.frame.controls) as f64 / h);
        let scale = scale.max(min_scale).min(max_scale).max(0.0);
        // If a very narrow display can't fit, keep the controls usable.
        let width = ((w * scale).round() as i32).max(min_w) + dx;
        let height = ((h * scale).round() as i32 + self.frame.controls).max(min_h) + self.borders.1;
        (width.min(self.work.width), height.min(self.work.height))
    }

    fn scale_in(&self, rect: Rect) -> f64 {
        let width = rect.width - self.borders.0;
        let height = rect.height - self.borders.1 - self.frame.controls;
        (width as f64 / self.frame.width as f64).min(height as f64 / self.frame.height as f64)
    }

    fn base_scale(&self) -> f64 {
        self.frame.diagonal.map_or_else(
            || self.scale_in(self.work),
            |pixels| pixels / (self.frame.width as f64).hypot(self.frame.height as f64),
        )
    }

    pub fn zoom(&self, current: Rect) -> f64 {
        self.scale_in(current) / self.base_scale()
    }

    pub fn floating(&self, anchor: Option<Rect>) -> Rect {
        let (width, height) = self.size(self.scale_in(self.work) / 3.0);
        if let Some(previous) = anchor {
            return self.work.centered(previous, (width, height));
        }
        Rect {
            x: self.work.x + (self.work.width - width - 16).max(0),
            y: self.work.y + (self.work.height - height - 16).max(0),
            width,
            height,
        }
    }

    pub fn scaled(&self, current: Rect, zoom: f64) -> Rect {
        self.work
            .centered(current, self.size(self.base_scale() * zoom))
    }

    // WM_SIZING identifies which edges are being dragged. Keep the opposite
    // corner fixed and follow whichever axis the user moves most.
    pub fn drag(&self, current: Rect, proposed: Rect, edge: u32) -> Rect {
        let horizontal = match edge {
            1 | 2 => true,
            3 | 6 => false,
            _ => proposed.width.abs_diff(current.width) >= proposed.height.abs_diff(current.height),
        };
        let scale = if horizontal {
            (proposed.width - self.borders.0) as f64 / self.frame.width as f64
        } else {
            (proposed.height - self.borders.1 - self.frame.controls) as f64
                / self.frame.height as f64
        };
        let (width, height) = self.size(scale);
        let mut x = proposed.x;
        let mut y = proposed.y;
        if matches!(edge, 1 | 4 | 7) {
            x += proposed.width - width;
        }
        if matches!(edge, 3..=5) {
            y += proposed.height - height;
        }
        Rect {
            x,
            y,
            width,
            height,
        }
    }
}

impl Rect {
    pub fn centered(self, current: Rect, size: (i32, i32)) -> Rect {
        let width = size.0.min(self.width);
        let height = size.1.min(self.height);
        Rect {
            x: (current.x + (current.width - width) / 2).clamp(self.x, self.x + self.width - width),
            y: (current.y + (current.height - height) / 2)
                .clamp(self.y, self.y + self.height - height),
            width,
            height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sizing(width: i32, height: i32) -> Sizing {
        Sizing {
            frame: Frame {
                width,
                height,
                controls: 160,
                floating: false,
                diagonal: Some((width as f64).hypot(height as f64)),
            },
            borders: (16, 40),
            minimum_client: (220, 320),
            work: Rect {
                x: -1920,
                y: 0,
                width: 1920,
                height: 1040,
            },
        }
    }

    #[test]
    fn floating_keeps_a_dragged_center_on_fold_and_clamps_to_a_new_monitor() {
        let mut s = sizing(1398, 2034);
        let old = Rect {
            x: -1200,
            y: 300,
            width: 400,
            height: 400,
        };
        let next = s.floating(Some(old));
        assert!((next.x + next.width / 2 + 1000).abs() <= 1);
        assert!((next.y + next.height / 2 - 500).abs() <= 1);
        s.work.x = 0;
        assert_eq!(s.floating(Some(old)).x, 0);
    }

    #[test]
    fn floating_fits_the_current_work_area_even_on_a_small_display() {
        let mut s = sizing(1920, 1080);
        s.frame.controls = 0;
        let r = s.floating(None);
        assert_eq!(r.x + r.width, -16);
        assert_eq!(r.y + r.height, 1024);
        assert!((r.height - 373).abs() <= 1);
        s.work.width = 200;
        s.work.height = 280;
        assert_eq!(s.floating(None), s.work);
    }

    #[test]
    fn physical_size_is_independent_of_airplay_resolution() {
        let mut s = sizing(640, 1360);
        s.frame.diagonal = Some(320f64.hypot(680.0));
        let rect = s.scaled(s.work, 1.);
        assert_eq!((rect.width, rect.height), (336, 880));
        assert_eq!(rect.x, -1128);
        assert_eq!(rect.y, 80);
    }

    #[test]
    fn small_phone_keeps_physical_height_even_below_minimum_window_width() {
        let mut s = sizing(480, 1040);
        s.frame.diagonal = Some(180f64.hypot(390.));
        let rect = s.scaled(s.work, 1.);
        assert_eq!((rect.width, rect.height), (236, 590));
        assert_eq!(
            Rect {
                width: rect.width - 16,
                height: rect.height - 200,
                ..rect
            }
            .fit(480, 1040)
            .width,
            180
        );
        s.frame.diagonal = None;
        assert_eq!(s.scaled(s.work, 1.).height, s.work.height);
    }

    #[test]
    fn fold_unfold_rotate_and_tablet_frames_fit_the_same_monitor() {
        let mut rect = Rect::default();
        for (w, h) in [
            (996, 2160),
            (1485, 2160),
            (2160, 1485),
            (2048, 1536),
            (1200, 1200),
        ] {
            let s = sizing(w, h);
            rect = s.scaled(rect, 1.);
            assert!(rect.x >= -1920 && rect.x + rect.width <= 0);
            assert!(rect.y >= 0 && rect.y + rect.height <= 1040);
            assert_eq!(rect.height, 1040);
            assert_eq!(
                rect.width - 16,
                (840.0 * w as f64 / h as f64).round() as i32
            );
        }
    }

    #[test]
    fn resize_survives_rotation_fold_and_resolution_changes() {
        let mut s = sizing(400, 800);
        let resized = s.scaled(s.work, 0.75);
        let zoom = s.zoom(resized);
        assert_eq!(zoom, 0.75);
        s.frame.width = 1600;
        s.frame.height = 800;
        let rotated = s.scaled(resized, zoom);
        assert_eq!((rotated.width, rotated.height), (616, 500));
        s.frame.diagonal = Some(1200f64.hypot(600.));
        assert_eq!(s.scaled(rotated, zoom).width, 916);
        s.frame.diagonal = None;
        assert!((s.zoom(s.scaled(rotated, zoom)) - zoom).abs() < 0.002);
    }

    #[test]
    fn restores_valid_geometry_and_clamps_to_a_remaining_display() {
        let saved = Placement {
            home: Some(Rect {
                x: 2000,
                y: 1200,
                width: 580,
                height: 860,
            }),
            mirror: Some(Rect {
                x: i32::MAX,
                ..Rect::default()
            }),
            zoom: Some(1.25),
            ..Default::default()
        };
        let read = Placement::decode(&serde_json::to_vec(&saved).unwrap());
        assert_eq!(read.home, saved.home);
        assert_eq!(read.zoom, Some(1.25));
        assert_eq!(read.mirror, None);
        let restored = sizing(400, 800)
            .work
            .centered(read.home.unwrap(), (580, 860));
        assert_eq!((restored.x, restored.y), (-580, 180));
        // Older versions wrote this file in place and could leave it cut short.
        let bytes = serde_json::to_vec(&saved).unwrap();
        for damaged in [&b""[..], b"corrupt", &bytes[..bytes.len() / 2]] {
            let read = Placement::decode(damaged);
            assert!(read.home.is_none() && read.mirror.is_none() && read.zoom.is_none());
        }
        assert!(Placement::decode(br#"{"zoom":-1}"#).zoom.is_none());
    }

    #[test]
    fn old_scale_migrates_once_and_resets_only_the_current_device() {
        let phone = "a".repeat(64);
        let tablet = "b".repeat(64);
        let mut saved = Placement::decode(br#"{"zoom":1.25}"#);
        assert_eq!(saved.scale(&phone, false), (1.25, true));
        assert_eq!(saved.scale(&tablet, false), (1.0, false));
        saved.remember_scale(&tablet, 0.65);
        let mut saved = Placement::decode(&serde_json::to_vec(&saved).unwrap());
        assert_eq!(saved.scale(&phone, false), (1.25, false));
        assert_eq!(saved.scale(&phone, true), (1.0, true));
        assert_eq!(saved.scale(&tablet, false), (0.65, false));
        assert_eq!(saved.scale(&phone, false), (1.0, false));
    }

    #[test]
    fn invalid_scale_entries_cannot_override_the_default() {
        let phone = "a".repeat(64);
        let mut saved = Placement::default();
        saved.remember_scale(&phone, -1.0);
        saved.remember_scale("untrusted", 2.0);
        let mut read = Placement::decode(&serde_json::to_vec(&saved).unwrap());
        assert!(read.scales.is_empty());
        assert_eq!(read.scale(&phone, false), (1.0, false));
    }

    #[test]
    fn drag_preserves_opposite_edge_and_video_ratio() {
        let s = sizing(400, 800);
        let current = s.scaled(s.work, 1.);
        let smaller = Rect {
            x: current.x + 100,
            width: current.width - 100,
            ..current
        };
        let rect = s.drag(current, smaller, 1);
        assert_eq!(rect.x + rect.width, current.x + current.width);
        assert_eq!(rect.height, 800);
        let top = Rect {
            y: current.y + 200,
            height: current.height - 200,
            ..current
        };
        let rect = s.drag(current, top, 5);
        assert_eq!(rect.y + rect.height, current.y + current.height);
        assert_eq!(rect.width, 316);
    }

    #[test]
    fn scaled_controls_and_small_work_area_still_fit() {
        let mut s = sizing(480, 1040);
        s.minimum_client = (440, 640);
        s.borders = (32, 80);
        s.frame.controls = 320;
        let rect = s.scaled(s.work, 1.);
        assert_eq!((rect.width, rect.height), (472, 1040));
        assert!(!sizing(0, 100).frame.valid());
        assert!(!sizing(8193, 100).frame.valid());
    }
}
