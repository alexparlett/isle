//! Focus by direction: the nearest window seen in a 45° cone from the focused one
//! (`p20a-windows.md` choice 13).

use smithay::utils::{Logical, Point};

use crate::state::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// Of `candidates`, the one whose centre is nearest `from` and within 45° of `direction`.
pub fn next(from: Point<f64, Logical>, direction: Direction, candidates: &[(u64, Point<f64, Logical>)]) -> Option<u64> {
    candidates
        .iter()
        .filter_map(|(id, centre)| {
            let d = *centre - from;
            let (along, across) = match direction {
                Direction::Left => (-d.x, d.y),
                Direction::Right => (d.x, d.y),
                Direction::Up => (-d.y, d.x),
                Direction::Down => (d.y, d.x),
            };
            (along > 0.0 && across.abs() <= along).then_some((*id, d.x.hypot(d.y)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

fn centre(rect: super::geometry::Rect) -> Point<f64, Logical> {
    let r = rect.to_f64();
    r.loc + r.size.downscale(2.0).to_point()
}

impl State {
    /// Focuses and raises the next window in `direction` among those seen on every screen,
    /// from the focused window or, with none, the middle of the screen with focus.
    pub fn focus_direction(&mut self, direction: Direction) {
        let focused = self.focused_window();
        let from = match focused.and_then(|id| self.isle.frame(id)) {
            Some(frame) => centre(frame),
            None => {
                let Some(output) = self.isle.output_with_focus().or_else(|| self.isle.active_output()) else {
                    return;
                };
                let Some(geometry) = self.isle.space.output_geometry(&output) else {
                    return;
                };
                centre(geometry)
            }
        };
        let candidates: Vec<(u64, Point<f64, Logical>)> = self
            .isle
            .wm
            .records
            .iter()
            .filter(|r| Some(r.id) != focused && r.parent.is_none() && self.isle.wm.is_shown(r.id))
            .filter_map(|r| Some((r.id, centre(self.isle.frame(r.id)?))))
            .collect();
        let Some(id) = next(from, direction, &candidates) else {
            return;
        };
        let window = self.isle.window_by_id(id);
        self.set_focus(window.as_ref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point<f64, Logical> {
        (x, y).into()
    }

    #[test]
    fn the_nearest_in_the_cone_is_chosen() {
        let from = p(500.0, 500.0);
        let windows = [(1, p(900.0, 500.0)), (2, p(700.0, 650.0)), (3, p(700.0, 800.0)), (4, p(100.0, 500.0))];
        assert_eq!(next(from, Direction::Right, &windows), Some(2), "within 45° and nearer");
        assert_eq!(next(from, Direction::Left, &windows), Some(4));
        assert_eq!(next(from, Direction::Down, &windows), Some(3), "2 is nearer the horizontal");
        assert_eq!(next(from, Direction::Up, &windows), None, "nothing found, nothing moves");
    }

    #[test]
    fn a_window_on_the_next_screen_is_found_past_the_edge() {
        let from = p(1800.0, 500.0);
        assert_eq!(next(from, Direction::Right, &[(7, p(2500.0, 400.0))]), Some(7));
    }
}
