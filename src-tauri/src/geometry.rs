use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, serde::Serialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Orientation {
    Portrait,
    TopLeft,
    TopRight,
    UpsideDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Ratio {
    Full,
    Tall,
    Wide,
    Classic,
}

impl Rect {
    pub fn valid_in(self, width: i32, height: i32) -> bool {
        self.x >= 0
            && self.y >= 0
            && self.width >= 2
            && self.height >= 2
            && self.x <= width - self.width
            && self.y <= height - self.height
    }

    // WebView layout and WM_SIZE arrive independently. Check the entire
    // viewport so a stale, smaller preview cannot pass during enlargement.
    pub fn in_viewport(self, viewport: Rect, width: i32, height: i32) -> Option<Self> {
        if viewport.x != 0
            || viewport.y != 0
            || viewport.width.abs_diff(width) > 1
            || viewport.height.abs_diff(height) > 1
            || !self.valid_in(viewport.width, viewport.height)
        {
            return None;
        }
        // Fractional display scaling can round a CSS edge one pixel outwards.
        let clipped = Self {
            width: self.width.min(width - self.x),
            height: self.height.min(height - self.y),
            ..self
        };
        clipped.valid_in(width, height).then_some(clipped)
    }

    pub fn fit(self, width: i32, height: i32) -> Self {
        if width < 1 || height < 1 || self.width < 1 || self.height < 1 {
            return Self::default();
        }
        let scale = (self.width as f64 / width as f64).min(self.height as f64 / height as f64);
        let width = (width as f64 * scale).round() as i32;
        let height = (height as f64 * scale).round() as i32;
        Self {
            x: self.x + (self.width - width) / 2,
            y: self.y + (self.height - height) / 2,
            width,
            height,
        }
    }

    pub fn picture(self, ratio: Ratio, orientation: Orientation) -> Self {
        let (w, h) = match ratio {
            Ratio::Full => return self,
            Ratio::Tall => (18, 39),
            Ratio::Wide => (11, 16),
            Ratio::Classic => (9, 16),
        };
        match orientation {
            Orientation::TopLeft | Orientation::TopRight => self.fit(h, w),
            _ => self.fit(w, h),
        }
    }

    pub fn map(self, p: Point, orientation: Orientation) -> Option<(u16, u16)> {
        self.map_range(p, orientation, 10000)
    }

    pub fn map_range(self, p: Point, orientation: Orientation, max: u16) -> Option<(u16, u16)> {
        let x = p.x.checked_sub(self.x)?;
        let y = p.y.checked_sub(self.y)?;
        if self.width < 2
            || self.height < 2
            || !(0..self.width).contains(&x)
            || !(0..self.height).contains(&y)
        {
            return None;
        }
        let u = x as f64 / (self.width - 1) as f64;
        let v = y as f64 / (self.height - 1) as f64;
        let (x, y) = match orientation {
            Orientation::Portrait => (u, v),
            Orientation::TopLeft => (1. - v, u),
            Orientation::TopRight => (v, 1. - u),
            Orientation::UpsideDown => (1. - u, 1. - v),
        };
        let max = f64::from(max);
        Some(((x * max).round() as u16, (y * max).round() as u16))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Orientation::*;
    const AREA: Rect = Rect {
        x: 0,
        y: 0,
        width: 800,
        height: 800,
    };

    #[test]
    fn fit_avoids_stretching_and_excludes_bars() {
        let preview = AREA.fit(1100, 1600);
        assert_eq!(
            preview,
            Rect {
                x: 125,
                y: 0,
                width: 550,
                height: 800
            }
        );
        assert_eq!(preview.picture(Ratio::Full, Portrait), preview);
        assert!(preview.map(Point { x: 124, y: 0 }, Portrait).is_none());
        assert!(preview.map(Point { x: 675, y: 0 }, Portrait).is_none());
        assert_eq!(
            preview.map(Point { x: 674, y: 799 }, Portrait),
            Some((10000, 10000))
        );
        assert!(
            preview
                .picture(Ratio::Tall, Portrait)
                .map(Point { x: 125, y: 0 }, Portrait)
                .is_none()
        );
        assert_eq!(AREA.picture(Ratio::Wide, TopRight).height, 550);
    }

    #[test]
    fn orientation_tracks_physical_top_edge() {
        let p = Point { x: 0, y: 0 };
        for (rotation, expected) in [
            (Portrait, (0, 0)),
            (TopLeft, (10000, 0)),
            (TopRight, (0, 10000)),
            (UpsideDown, (10000, 10000)),
        ] {
            assert_eq!(AREA.map(p, rotation), Some(expected));
        }
    }

    #[test]
    fn resize_rejects_stale_measurements_in_both_directions_then_recovers() {
        let stage = Rect {
            y: 58,
            height: 604,
            ..AREA
        };
        assert_eq!(stage.in_viewport(AREA, 800, 800), Some(stage));
        assert_eq!(stage.in_viewport(AREA, 900, 800), None);
        assert_eq!(stage.in_viewport(AREA, 700, 800), None);
        assert_eq!(stage.in_viewport(AREA, 800, 760), None);
        assert_eq!(stage.in_viewport(AREA, 0, 0), None);
        let smaller = Rect {
            width: 700,
            ..stage
        };
        assert_eq!(
            smaller.in_viewport(Rect { width: 700, ..AREA }, 700, 800),
            Some(smaller)
        );
    }

    #[test]
    fn only_a_rounding_pixel_can_be_clipped_at_the_client_edge() {
        assert_eq!(
            AREA.in_viewport(AREA, 799, 799),
            Some(Rect {
                width: 799,
                height: 799,
                ..AREA
            })
        );
        assert_eq!(AREA.in_viewport(AREA, 798, 800), None);
        assert_eq!(Rect { x: 1, ..AREA }.in_viewport(AREA, 800, 800), None);
        assert_eq!(Rect::default().in_viewport(AREA, 800, 800), None);
    }

    #[test]
    fn invalid_layouts_are_rejected() {
        assert!(!AREA.valid_in(799, 800));
        assert!(AREA.valid_in(800, 800));
        assert!(AREA.fit(0, 1).map(Point { x: 0, y: 0 }, Portrait).is_none());
    }
}
