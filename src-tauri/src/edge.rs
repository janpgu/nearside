use crate::geometry::{Point, Rect};
use serde::Deserialize;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Edge {
    Left,
    Right,
}

#[derive(Default)]
pub struct Crossing {
    pending: Option<(Edge, Instant, Instant)>,
}

impl Crossing {
    // A real dwell takes multiple foreground samples. Never treat a slow or
    // suspended worker as time spent deliberately holding the edge.
    pub fn sample(
        &mut self,
        side: Edge,
        monitor: Rect,
        picture: Rect,
        cursor: Point,
        now: Instant,
    ) -> Option<Point> {
        let pending = self.pending.take();
        if monitor.width < 100 || monitor.height < 100 || picture.width < 40 || picture.height < 40
        {
            return None;
        }
        let x = match side {
            Edge::Left => monitor.x,
            Edge::Right => monitor.x + monitor.width - 1,
        };
        let height = cursor.y - monitor.y;
        if cursor.x != x
            || !(monitor.height / 10..monitor.height - monitor.height / 10).contains(&height)
            || ((picture.x..picture.x + picture.width).contains(&cursor.x)
                && (picture.y..picture.y + picture.height).contains(&cursor.y))
        {
            return None;
        }
        let start = match pending {
            Some((previous, start, last))
                if previous == side && now.duration_since(last) < Duration::from_millis(170) =>
            {
                start
            }
            _ => now,
        };
        if now.duration_since(start) < Duration::from_millis(220) {
            self.pending = Some((side, start, now));
            return None;
        }
        let inset = (picture.width / 16).clamp(10, 32);
        let target = Point {
            x: match side {
                Edge::Right => picture.x + inset,
                Edge::Left => picture.x + picture.width - 1 - inset,
            },
            y: picture.y
                + (i64::from(height) * i64::from(picture.height) / i64::from(monitor.height))
                    as i32,
        };
        ((monitor.x..monitor.x + monitor.width).contains(&target.x)
            && (monitor.y..monitor.y + monitor.height).contains(&target.y))
        .then_some(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCREEN: Rect = Rect {
        x: -1920,
        y: -100,
        width: 1920,
        height: 1000,
    };
    const PHONE: Rect = Rect {
        x: -900,
        y: 0,
        width: 320,
        height: 700,
    };
    #[test]
    fn enters_the_near_side_at_the_same_relative_height() {
        for (side, x, dest) in [(Edge::Right, -1, -880), (Edge::Left, -1920, -601)] {
            let mut tracker = Crossing::default();
            let start = Instant::now();
            let mut sample = |ms| {
                tracker.sample(
                    side,
                    SCREEN,
                    PHONE,
                    Point { x, y: 400 },
                    start + Duration::from_millis(ms),
                )
            };
            for ms in [0, 80, 160] {
                assert!(sample(ms).is_none());
            }
            let point = sample(240).unwrap();
            assert_eq!((point.x, point.y), (dest, 350));
            assert!(sample(320).is_none());
        }
    }
    #[test]
    fn rejects_corners_stalls_and_an_edge_already_inside_the_picture() {
        let mut tracker = Crossing::default();
        let start = Instant::now();
        for (ms, x, y) in [
            (0, -1, 400),
            (80, -1, 400),
            (160, -1, 400),
            (240, -2, 400),
            (320, -1, 400),
            (900, -1, 400),
            (980, -1, -100),
            (1060, -1, 400),
        ] {
            assert!(
                tracker
                    .sample(
                        Edge::Right,
                        SCREEN,
                        PHONE,
                        Point { x, y },
                        start + Duration::from_millis(ms)
                    )
                    .is_none()
            );
        }
        for ms in [1140, 1220, 1300, 1380] {
            assert!(
                tracker
                    .sample(
                        Edge::Right,
                        SCREEN,
                        Rect { x: -320, ..PHONE },
                        Point { x: -1, y: 400 },
                        start + Duration::from_millis(ms)
                    )
                    .is_none()
            );
        }
    }
}
