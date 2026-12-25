use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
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

#[derive(Clone, Copy, Debug, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Orientation {
    Portrait,
    TopLeft,
    TopRight,
    UpsideDown,
}

#[derive(Clone, Copy, Debug, Deserialize, serde::Serialize)]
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
        Some(((x * 10000.).round() as u16, (y * 10000.).round() as u16))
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
    fn invalid_layouts_are_rejected() {
        assert!(!AREA.valid_in(799, 800));
        assert!(AREA.valid_in(800, 800));
        assert!(AREA.fit(0, 1).map(Point { x: 0, y: 0 }, Portrait).is_none());
    }
}
