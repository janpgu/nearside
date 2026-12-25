use crate::geometry::Rect;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Frame {
    pub width: i32,
    pub height: i32,
    pub controls: i32,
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

    pub fn actual_size(&self, current: Rect) -> Rect {
        let diagonal = (self.frame.width as f64).hypot(self.frame.height as f64);
        let scale = self
            .frame
            .diagonal
            .map_or(f64::INFINITY, |pixels| pixels / diagonal);
        self.work.centered(current, self.size(scale))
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
    fn physical_size_is_independent_of_airplay_resolution() {
        let mut s = sizing(640, 1360);
        s.frame.diagonal = Some(320f64.hypot(680.0));
        let rect = s.actual_size(s.work);
        assert_eq!((rect.width, rect.height), (336, 880));
        assert_eq!(rect.x, -1128);
        assert_eq!(rect.y, 80);
    }

    #[test]
    fn small_phone_keeps_physical_height_even_below_minimum_window_width() {
        let mut s = sizing(480, 1040);
        s.frame.diagonal = Some(180f64.hypot(390.));
        let rect = s.actual_size(s.work);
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
        assert_eq!(s.actual_size(s.work).height, s.work.height);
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
            rect = s.actual_size(rect);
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
    fn drag_preserves_opposite_edge_and_video_ratio() {
        let s = sizing(400, 800);
        let current = s.actual_size(s.work);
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
        let rect = s.actual_size(s.work);
        assert_eq!((rect.width, rect.height), (472, 1040));
        assert!(!sizing(0, 100).frame.valid());
        assert!(!sizing(8193, 100).frame.valid());
    }
}
